/* ==========================================================================
   Omen — Ctrl+D In-Game Item Check Popup Controller
   ========================================================================== */
(async () => {
  "use strict";
  const CS = (window.OmenModules && window.OmenModules.compareShared) || {};
  const tauri = window.__TAURI__;
  const inv = (tauri && tauri.core && tauri.core.invoke) || (window.__TAURI_INTERNALS__ && window.__TAURI_INTERNALS__.invoke);
  let apiBase = /^https?:\/\/(localhost|127\.0\.0\.1)/i.test(location.href) ? location.origin : "http://127.0.0.1:8765";
  if (inv) {
    try {
      const p = await inv("get_api_port");
      if (p) apiBase = `http://127.0.0.1:${p}`;
    } catch (_) {}
  }

  async function apiCall(path, opts = {}) {
    if (inv) {
      const txt = await inv("local_api", { method: (opts.method || "GET").toUpperCase(), path, body: opts.body || null });
      return JSON.parse(txt);
    }
    const resp = await fetch(`${apiBase}${path}`, { cache: "no-store", ...opts });
    if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
    return resp.json();
  }

  async function copyTextSafe(text) {
    const val = String(text || "");
    if (!val) return false;
    try {
      const r = await apiCall("/api/copy-text", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ text: val })
      });
      if (r && r.ok !== false) return true;
    } catch (_) {}
    try {
      if (navigator.clipboard && navigator.clipboard.writeText) {
        await navigator.clipboard.writeText(val);
        return true;
      }
    } catch (_) {}
    return false;
  }

  function esc(s) {
    return String(s == null ? "" : s)
      .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  }

  function fin(v, fallback = 0) {
    const n = Number(v);
    return Number.isFinite(n) ? n : fallback;
  }

  function setTextWithTitle(idOrEl, text) {
    const el = typeof idOrEl === "string" ? document.getElementById(idOrEl) : idOrEl;
    if (!el) return;
    const val = String(text == null ? "" : text);
    el.textContent = val;
    el.title = val;
  }

  // Crisp inline vector SVG primitives (Zero Emojis / Zero Extended_Pictographic chars)
  const popSvg = (d) => `<svg class="ico-pop" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.85" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${d}</svg>`;
  const SVG_WARN = popSvg(`<path d="M10.3 3.9L1.8 18.2A1.8 1.8 0 0 0 3.4 21h17.2a1.8 1.8 0 0 0 1.6-2.8L13.7 3.9a1.9 1.9 0 0 0-3.4 0z"/><path d="M12 9.2v4.6M12 17.2h.01"/>`);
  const SVG_STAR = `<svg class="ico-pop" viewBox="0 0 24 24" fill="currentColor" stroke="none" aria-hidden="true"><path d="M12 2.5l2.8 6 6.5.8-4.8 4.5 1.3 6.5L12 17.1 6.2 20.3l1.3-6.5-4.8-4.5 6.5-.8L12 2.5z"/></svg>`;
  const SVG_SCISSORS = popSvg(`<circle cx="6" cy="6" r="2.8"/><circle cx="6" cy="18" r="2.8"/><path d="M20 4L8.2 15.8M14.5 14.5L20 20M8.2 8.2L12 12"/>`);
  const SVG_ARROW_UP = popSvg(`<path d="M12 19V5M6 11l6-6 6 6"/>`);
  const SVG_X = popSvg(`<path d="M18 6L6 18M6 6l12 12"/>`);
  const SVG_CHECK = popSvg(`<path d="M20 6L9 17l-5-5"/>`);
  const SVG_EXT = popSvg(`<path d="M14 5h5v5"/><path d="M10 14L19 5"/><path d="M19 13v6H5V5h6"/>`);
  const POP_SKEL_KPIS = `<div class="omen-skeleton pop-skel-kpi"></div><div class="omen-skeleton pop-skel-kpi"></div><div class="omen-skeleton pop-skel-kpi"></div><div class="omen-skeleton pop-skel-kpi"></div>`;

  // ---- Lazy Item Art Map Loader (fetched once, zero blocking) ----
  let artMapData = null;
  let artMapPromise = null;
  function loadArtMapOnce() {
    if (artMapData) return Promise.resolve(artMapData);
    if (!artMapPromise) {
      artMapPromise = fetch("./assets/item_art_map.json", { cache: "force-cache" })
        .then(r => (r.ok ? r.json() : null))
        .then(j => { artMapData = j || null; return artMapData; })
        .catch(() => null);
    }
    return artMapPromise;
  }
  loadArtMapOnce();

  const iconWrapEl = document.getElementById("popItemIconWrap");
  const iconImgEl = document.getElementById("popItemIcon");
  iconImgEl.onerror = () => {
    iconWrapEl.classList.remove("show");
    iconImgEl.removeAttribute("src");
    syncHeight();
  };

  function clearItemIcon() {
    iconWrapEl.classList.remove("show");
    iconImgEl.removeAttribute("src");
  }

  function resolveArtUrlFromMap(map, candidates, preferSupport = false) {
    if (!map || typeof map !== "object") return "";
    const prefix = String(map.cdnPrefix || "https://cdn.poe2db.tw/image/");
    const items = map.items || {};
    const supports = map.supports || {};
    const lookupKey = (rawKey) => {
      if (!rawKey) return "";
      const k = String(rawKey).trim().toLowerCase();
      if (!k) return "";
      const variants = [
        k,
        k.replace(/['’]/g, ""),
        k.replace(/^(superior|exceptional|corrupted|sanctified|mirrored)\s+/i, ""),
        k.replace(/\s+\(tier\s*\d+\)$/i, ""),
        k.replace(/\s+(i|ii|iii|iv|v)$/i, "")
      ];
      const tables = preferSupport ? [supports, items] : [items, supports];
      for (const tbl of tables) {
        for (const v of variants) {
          if (v && tbl[v]) return `${prefix}${tbl[v]}`;
        }
      }
      return "";
    };
    for (const c of candidates) {
      const hit = lookupKey(c);
      if (hit) return hit;
    }
    return "";
  }

  function applyIconUrl(url) {
    if (!url) {
      clearItemIcon();
      return;
    }
    const clean = String(url).trim();
    if (!/^https:\/\/(?:cdn\.poe2db\.tw\/image\/|web\.poecdn\.com\/)/i.test(clean)) {
      clearItemIcon();
      return;
    }
    iconImgEl.src = `${apiBase}/api/art/proxy?url=${encodeURIComponent(clean)}`;
    iconWrapEl.classList.add("show");
  }

  function setPopupItemIcon(seq, candidates, explicitIconUrl = "", preferSupport = false) {
    if (explicitIconUrl) {
      applyIconUrl(explicitIconUrl);
      return;
    }
    if (artMapData) {
      applyIconUrl(resolveArtUrlFromMap(artMapData, candidates, preferSupport));
      return;
    }
    clearItemIcon();
    loadArtMapOnce().then(map => {
      if (seq !== lastSeq || !map) return;
      const url = resolveArtUrlFromMap(map, candidates, preferSupport);
      if (url) {
        applyIconUrl(url);
        syncHeight();
      }
    });
  }

  // ---- Core Element References ----
  const card = document.getElementById("popCard");
  const hdrEl = document.getElementById("popHdr");
  const scrollEl = document.getElementById("popScroll");
  const footerEl = document.getElementById("popFooter");
  const valCardEl = document.getElementById("popValuationCard");
  const listingsEl = document.getElementById("popListings");

  const priceTabEl = document.getElementById("popPriceTab");
  const craftTabEl = document.getElementById("popCraftTab");
  const historyTabEl = document.getElementById("popHistoryTab");
  const modsTabEl = document.getElementById("popModsTab");

  const filterPanelEl = document.getElementById("popFilterPanel");
  const craftDrawerEl = document.getElementById("popCraftDrawer");
  const historyDrawerEl = document.getElementById("popHistoryDrawer");
  const modsDrawerEl = document.getElementById("popModsDrawer");

  const primaryCtaBtn = document.getElementById("primaryCtaBtn");
  const secondaryCtaBtn = document.getElementById("secondaryCtaBtn");
  const secondaryActionRow = document.getElementById("secondaryActionRow");
  const listingsBtn = document.getElementById("listingsBtn");
  const undoEquipBtn = document.getElementById("undoEquipBtn");

  // ---- Popup Session State ----
  let lastSeq = 0;
  let retryTimer = null;
  let bootRetries = 0;
  let gemDismissTimer = null;
  let currentRaw = "";
  let currentData = null;
  let currentArchetype = "";
  let activeSlotIdx = 0;
  let activeEquipSlot = "";
  let useFairView = false;
  let rangeMode = "relaxed"; // "exact" | "relaxed" | "any"
  let listingsSeq = 0;

  // Exact-stat trade filter state
  let pfStatusMode = "securable"; // "securable" (Instant Buyout, default ON) | "available" (All Online)
  let pfCorrupted = null;         // null ("any") | false ("no") | true ("yes")
  let pfSanctified = null;        // null ("any") | true ("yes")
  let pfAnyExplicit = false;      // Frac/Des -> Any Explicit
  let pfIlvlMin = null;           // number | null
  let modCustomBounds = new Map(); // "m:0" | "p:0" -> string value

  // Valuation & Quick-List state
  let quickListMode = "~b/o";     // "~b/o" | "~price"
  let lastLiveCheckResult = null;
  let currentDivRate = 300;
  let bvcFetchLoading = false;
  let bvcFetchError = "";
  let bvcSyncSig = "";
  let bvcSyncSeq = 0;
  let qlFeedbackTimer = null;
  let sessionHistory = [];        // local fallback session history

  // Action hierarchy state
  let actionState = {
    mode: "trade",         // "trade" | "equip_upgrade" | "equip_secondary" | "equip_blocked" | "gem"
    slotName: "",
    blockReason: "",
    equippedSlot: "",
    tradeEnabled: false,
    tradeLoading: false,
    showLiveCheck: false
  };

  // Mutually exclusive drawer tab: "" | "price" | "craft" | "history" | "mods"
  let openDrawer = "";
  let craftCache = new Map();
  let activeCraftData = null;
  let activeCraftFilter = "best";
  let filterCountLabel = 0;
  let modsCountLabel = 0;

  // 1-Click Equip Undo & Per-Item Equipped Slot state
  let equipUndoTimer = null;
  let equipUndoInterval = null;
  let equipUndoState = null;
  const equippedSlotsThisItem = new Set();

  // Carved Support Gem Skill Target state
  let supportTargetGroups = [];
  let selectedSupportTarget = null;

  // Short-TTL cache for GET /api/gem-advice
  let gemAdviceCache = new Map();

  function triggerRevealAnimation() {
    card.classList.remove("reveal");
    void card.offsetWidth;
    card.classList.add("reveal");
  }

  function pauseEquipUndoTimers() {
    clearTimeout(equipUndoTimer);
    clearInterval(equipUndoInterval);
    equipUndoTimer = null;
    equipUndoInterval = null;
  }

  function clearEquipUndoTimers() {
    pauseEquipUndoTimers();
    equipUndoState = null;
  }

  function renderActionButtons() {
    const st = actionState;
    primaryCtaBtn.className = "pop-btn primary";
    secondaryCtaBtn.className = "pop-btn sec";
    primaryCtaBtn.title = "";
    secondaryCtaBtn.title = "";
    primaryCtaBtn.classList.toggle("loading", !!st.tradeLoading && st.mode === "trade");

    const showLive = !!st.showLiveCheck;
    listingsBtn.style.display = showLive ? "inline-flex" : "none";

    if (st.mode === "gem") {
      primaryCtaBtn.dataset.action = "sync_gem";
      primaryCtaBtn.textContent = "SYNC GEM TO POB2";
      primaryCtaBtn.disabled = false;

      secondaryCtaBtn.style.display = "inline-flex";
      secondaryCtaBtn.dataset.action = "trade";
      secondaryCtaBtn.textContent = "OPEN ON TRADE 2";
      secondaryCtaBtn.disabled = !st.tradeEnabled;
      secondaryActionRow.style.display = "flex";
    } else if (st.mode === "equip_upgrade") {
      // True non-blocked upgrade: EQUIP is the single matte brass Primary CTA
      primaryCtaBtn.dataset.action = "equip";
      if (st.equippedSlot) {
        primaryCtaBtn.className = "pop-btn equipped";
        primaryCtaBtn.innerHTML = `${SVG_CHECK} Equipped to ${esc(st.equippedSlot)}`;
        primaryCtaBtn.disabled = true;
      } else {
        primaryCtaBtn.textContent = `EQUIP → ${st.slotName}`;
        primaryCtaBtn.disabled = false;
      }

      secondaryCtaBtn.style.display = "inline-flex";
      secondaryCtaBtn.dataset.action = "trade";
      secondaryCtaBtn.textContent = "OPEN ON TRADE 2";
      secondaryCtaBtn.disabled = !st.tradeEnabled;
      secondaryActionRow.style.display = "flex";
    } else if (st.mode === "equip_secondary") {
      // Non-upgrade equippable: OPEN ON TRADE 2 is Primary CTA, EQUIP is secondary outline
      primaryCtaBtn.dataset.action = "trade";
      primaryCtaBtn.textContent = "OPEN ON TRADE 2";
      primaryCtaBtn.disabled = !st.tradeEnabled;

      secondaryCtaBtn.style.display = "inline-flex";
      secondaryCtaBtn.dataset.action = "equip";
      if (st.equippedSlot) {
        secondaryCtaBtn.className = "pop-btn equipped";
        secondaryCtaBtn.innerHTML = `${SVG_CHECK} Equipped (${esc(st.equippedSlot)})`;
        secondaryCtaBtn.disabled = true;
      } else {
        secondaryCtaBtn.textContent = `EQUIP → ${st.slotName}`;
        secondaryCtaBtn.disabled = false;
      }
      secondaryActionRow.style.display = "flex";
    } else if (st.mode === "equip_blocked") {
      // BLOCKED raw verdict (even under Fair View!): OPEN ON TRADE 2 is Primary CTA, NEEDS RUNES/REQ is disabled outline!
      primaryCtaBtn.dataset.action = "trade";
      primaryCtaBtn.textContent = "OPEN ON TRADE 2";
      primaryCtaBtn.disabled = !st.tradeEnabled;

      secondaryCtaBtn.style.display = "inline-flex";
      secondaryCtaBtn.dataset.action = "blocked";
      secondaryCtaBtn.className = "pop-btn blocked";
      secondaryCtaBtn.textContent = "NEEDS RUNES/REQ";
      secondaryCtaBtn.disabled = true;
      secondaryCtaBtn.title = st.blockReason || "Requirements or runes needed before equipping";
      secondaryActionRow.style.display = "flex";
    } else {
      // Pure Trade primary CTA (Currency, Uncut Gem, Waystone, Craft Base, Unidentified)
      primaryCtaBtn.dataset.action = "trade";
      primaryCtaBtn.textContent = "OPEN ON TRADE 2";
      primaryCtaBtn.disabled = !st.tradeEnabled;

      secondaryCtaBtn.style.display = "none";
      secondaryActionRow.style.display = showLive ? "flex" : "none";
    }
  }

  function configureEquipAction(slotName = "", isTrueUpgrade = false, isBlocked = false, blockReason = "", isSelfEquipped = false) {
    const nextSlot = slotName || "";
    const keepUndo = Boolean(
      !isSelfEquipped &&
      nextSlot &&
      equipUndoState &&
      (equipUndoState.slot === nextSlot || equipUndoState.requestedSlot === nextSlot)
    );
    if (!keepUndo) {
      clearEquipUndoTimers();
      undoEquipBtn.style.display = "none";
      undoEquipBtn.disabled = false;
      undoEquipBtn.textContent = "Undo";
    }
    activeEquipSlot = nextSlot;
    actionState.slotName = activeEquipSlot;
    actionState.blockReason = blockReason || "";
    const alreadyEquippedNow = Boolean(!isSelfEquipped && activeEquipSlot && equippedSlotsThisItem.has(activeEquipSlot));
    actionState.equippedSlot = alreadyEquippedNow ? activeEquipSlot : "";
    if (!activeEquipSlot || isSelfEquipped) {
      actionState.mode = "trade";
    } else if (isBlocked) {
      actionState.mode = "equip_blocked";
    } else if (isTrueUpgrade) {
      actionState.mode = "equip_upgrade";
    } else {
      actionState.mode = "equip_secondary";
    }
    renderActionButtons();
  }

  function setTradeBtnState(enabled, loading = false) {
    actionState.tradeEnabled = !!enabled;
    actionState.tradeLoading = !!loading;
    renderActionButtons();
  }

  function dismiss() {
    clearTimeout(gemDismissTimer);
    gemDismissTimer = null;
    clearEquipUndoTimers();
    if (inv) inv("hide_popup").catch(() => {});
  }

  function openTradeUrl(url) {
    if (!url) return;
    apiCall("/api/open-url", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ url })
    }).catch(() => {});
    dismiss();
  }

  async function openMainCraftLab(slotName) {
    const raw = currentRaw;
    if (!raw) return;
    const now = Date.now();
    try {
      localStorage.setItem("omen_open_craft_lab_payload", JSON.stringify({
        ts: now,
        rawText: raw,
        slotName: slotName || ""
      }));
      localStorage.setItem("omen_open_craft_lab", String(now));
    } catch (_) {}

    // Broadcast via /api/action (open_craft_lab) for main app & browser tabs
    apiCall("/api/action", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ action: "open_craft_lab", rawText: raw, slotName: slotName || "", ts: now })
    }).catch(() => {});

    if (currentArchetype === "craft_base") {
      apiCall("/api/calc/compare", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ rawText: raw, slotName: slotName || null, mirrorToInspector: true })
      }).catch(() => {});
    }

    try {
      let mainWin = null;
      if (tauri && tauri.webviewWindow && tauri.webviewWindow.WebviewWindow && tauri.webviewWindow.WebviewWindow.getByLabel) {
        mainWin = await tauri.webviewWindow.WebviewWindow.getByLabel("main");
      } else if (tauri && tauri.window && tauri.window.Window && tauri.window.Window.getByLabel) {
        mainWin = await tauri.window.Window.getByLabel("main");
      } else if (tauri && tauri.window && tauri.window.getAllWindows) {
        const wins = await tauri.window.getAllWindows();
        mainWin = Array.isArray(wins) ? wins.find(w => w && w.label === "main") : null;
      }
      if (mainWin) {
        if (mainWin.show) await mainWin.show().catch(() => {});
        if (mainWin.unminimize) await mainWin.unminimize().catch(() => {});
        if (mainWin.setFocus) await mainWin.setFocus().catch(() => {});
      }
    } catch (_) {}

    dismiss();
  }

  document.getElementById("closeBtn").onclick = dismiss;
  window.addEventListener("keydown", (e) => { if (e.key === "Escape") dismiss(); });

  function syncHeight() {
    requestAnimationFrame(() => {
      const h = Math.ceil(hdrEl.offsetHeight + scrollEl.scrollHeight + footerEl.offsetHeight) + 8;
      if (inv) inv("set_popup_height", { height: h }).catch(() => {});
    });
  }

  function updateTabLabels() {
    priceTabEl.innerHTML = filterCountLabel > 0
      ? `Price &amp; List <span class="tab-cnt">(${filterCountLabel})</span>`
      : `Price &amp; List`;
    modsTabEl.innerHTML = modsCountLabel > 0
      ? `Mods <span class="tab-cnt">(${modsCountLabel})</span>`
      : `Mods`;
  }

  function setOpenDrawer(next) {
    openDrawer = (openDrawer === next) ? "" : next;

    filterPanelEl.classList.toggle("open", openDrawer === "price");
    craftDrawerEl.classList.toggle("open", openDrawer === "craft");
    historyDrawerEl.classList.toggle("open", openDrawer === "history");
    modsDrawerEl.classList.toggle("open", openDrawer === "mods");

    priceTabEl.classList.toggle("active", openDrawer === "price");
    craftTabEl.classList.toggle("active", openDrawer === "craft");
    historyTabEl.classList.toggle("active", openDrawer === "history");
    modsTabEl.classList.toggle("active", openDrawer === "mods");

    priceTabEl.setAttribute("aria-selected", String(openDrawer === "price"));
    craftTabEl.setAttribute("aria-selected", String(openDrawer === "craft"));
    historyTabEl.setAttribute("aria-selected", String(openDrawer === "history"));
    modsTabEl.setAttribute("aria-selected", String(openDrawer === "mods"));

    syncHeight();
  }

  const fmtPct = (v) => CS.fmtSignedPct(v);
  const fmtInt = (v) => CS.fmtSignedInt(v);
  function fmtExCost(costEx, costDiv) {
    if (costDiv != null && Number.isFinite(Number(costDiv)) && Number(costDiv) >= 1.0) {
      return `~${Number(costDiv).toFixed(2)} Div`;
    }
    if (costEx != null && Number.isFinite(Number(costEx)) && Number(costEx) > 0) {
      const n = Number(costEx);
      return `~${n >= 20 ? Math.round(n) : n.toFixed(1)} Ex`;
    }
    return "";
  }
  function fmtUnitEx(ex) {
    const n = fin(ex, 0);
    if (n >= 100) return `${Math.round(n)} Ex`;
    if (n >= 10) return `${n.toFixed(1)} Ex`;
    return `${n.toFixed(2)} Ex`;
  }
  const fmtAgo = (ts) => CS.formatRelativeAge(ts);
  const verdictStyle = (v) => CS.verdictColor(v, "popup");
  const prettyVerdict = (v) => CS.prettyVerdict(v);

  // ---- Per-Slot Fair Compare & Offhand Weapon Helpers (Shared SSOT) ----
  const isDpsWeaponSlot = (slotName, parsedItem) => CS.isDpsWeaponSlot(slotName, parsedItem);
  const resolveFairCompareForSlot = (cmp, slotName) => CS.resolveFairCompareForSlot(cmp, slotName);
  const effectiveDpsDelta = (d) => CS.effectiveDpsDelta(d);
  const shouldAutoEnableFairView = (rawDelta, fc, parsedItem, cmp = null) => CS.shouldAutoEnableFairView(rawDelta, fc, parsedItem, cmp);

  // ---- Parse PoE 2 Prefix / Suffix Affix Tiers + Special Item Flags ----
  function parseAffixTiers(raw, rarity, itemClass = "") {
    const text = String(raw || "");
    const parsedMods = [];
    let prefixCount = 0;
    let suffixCount = 0;
    let topTierCount = 0;
    const rawLines = text.split(/\r?\n/);
    let hasUnrevealedDesecrated = false;
    let hasMutatedHeader = false;
    for (let i = 0; i < rawLines.length; i++) {
      const ln = rawLines[i].trim();
      if (/^Desecrated\s+(Prefix|Suffix)$/i.test(ln)) {
        hasUnrevealedDesecrated = true;
        if (/prefix/i.test(ln)) prefixCount++;
        else suffixCount++;
        continue;
      }
      const hdrM = ln.match(/^\{\s*(?:(Desecrated|Fractured|Crafted|Bloodmarked|Mutated|Vaal\s+Unique)\s+)?(Prefix|Suffix)\s+Modifier\s+"([^"]+)"(?:\s*\(Tier:\s*(\d+)\))?/i);
      if (!hdrM) continue;
      if (hdrM[1] && /mutated|vaal\s+unique/i.test(hdrM[1])) hasMutatedHeader = true;
      const kind = hdrM[2].toLowerCase() === "prefix" ? "Prefix" : "Suffix";
      const modName = hdrM[3];
      const tier = hdrM[4] ? Number(hdrM[4]) : 0;
      if (kind === "Prefix") prefixCount++;
      else suffixCount++;
      if (tier > 0 && tier <= 2) topTierCount++;
      parsedMods.push({ kind, name: modName, tier });
    }
    const rarLow = String(rarity || "").toLowerCase();
    const isJewel = /\bjewels?\b/i.test(itemClass) || /^Item Class:.*Jewel/im.test(text);
    const isFlaskCharm = /\b(flasks?|charms?)\b/i.test(itemClass) || /^Item Class:.*(Flask|Charm)/im.test(text);
    let maxAffix = 0;
    if (rarLow === "normal") maxAffix = isFlaskCharm ? 1 : (isJewel ? 2 : 3);
    else if (rarLow === "magic") maxAffix = 1;
    else if (rarLow === "rare") maxAffix = isJewel ? 2 : 3;

    const hasAdvancedTiers = parsedMods.length > 0 || hasUnrevealedDesecrated;
    const doubleCorrupted = /^Twice Corrupted$/im.test(text);
    const corrupted = doubleCorrupted || /^Corrupted$/im.test(text);
    const sanctified = /^Sanctified$/im.test(text);
    const mirrored = /^Mirrored$/im.test(text);
    const unidentified = /^Unidentified$/im.test(text);
    const mutated = hasMutatedHeader || /^Mutated$/im.test(text) || /^Vaal Unique$/im.test(text);

    let openPrefixes = 0;
    let openSuffixes = 0;
    if (rarLow === "normal" && maxAffix > 0) {
      openPrefixes = maxAffix;
      openSuffixes = maxAffix;
    } else if (hasAdvancedTiers && maxAffix > 0) {
      openPrefixes = Math.max(0, maxAffix - prefixCount);
      openSuffixes = Math.max(0, maxAffix - suffixCount);
    }
    return {
      parsedMods, hasAdvancedTiers, prefixCount, suffixCount,
      openPrefixes, openSuffixes, topTierCount, maxAffix,
      hasUnrevealedDesecrated, corrupted, doubleCorrupted, sanctified, mirrored, unidentified, mutated,
      isJewel, isFlaskCharm
    };
  }

  // Render inline muted mono affix summary directly under base type (zero pill soup)
  function renderAffixStrip(raw, rarity, itemClass = "", craftOverride = null, parsedOverride = null) {
    const stripEl = document.getElementById("popAffixStrip");
    const info = parseAffixTiers(raw, rarity, itemClass);

    const pCnt = craftOverride ? fin(craftOverride.prefixCount, info.prefixCount) : info.prefixCount;
    const sCnt = craftOverride ? fin(craftOverride.suffixCount, info.suffixCount) : info.suffixCount;
    const oP = craftOverride ? fin(craftOverride.openPrefixes, info.openPrefixes) : info.openPrefixes;
    const oS = craftOverride ? fin(craftOverride.openSuffixes, info.openSuffixes) : info.openSuffixes;
    const maxA = craftOverride ? Math.max(fin(craftOverride.maxPrefixes, 0), fin(craftOverride.maxSuffixes, 0)) : info.maxAffix;

    const isSanctified = info.sanctified || Boolean(parsedOverride && parsedOverride.sanctified);
    const isMirrored = info.mirrored || Boolean(parsedOverride && parsedOverride.mirrored);
    const isDoubleCorrupted = info.doubleCorrupted || Boolean(parsedOverride && parsedOverride.doubleCorrupted);
    const isCorrupted = info.corrupted || isDoubleCorrupted || Boolean(parsedOverride && parsedOverride.corrupted);
    const isMutated = info.mutated || Boolean(parsedOverride && parsedOverride.mutated);

    const rarLow = String(rarity || "").toLowerCase();
    const showForNormal = rarLow === "normal" && maxA > 0;
    const hasSpecialFlags = isSanctified || isMirrored || isCorrupted || isMutated || info.unidentified;
    if (!info.hasAdvancedTiers && !craftOverride && !showForNormal && !hasSpecialFlags) {
      stripEl.className = "affix-inline";
      stripEl.innerHTML = "";
      stripEl.title = "";
      return info;
    }

    const parts = [];
    if (info.hasAdvancedTiers || craftOverride || showForNormal) {
      parts.push(`<span>${pCnt}P/${sCnt}S</span>`);
      const openParts = [];
      if (oP > 0) openParts.push(`${oP} Open P`);
      if (oS > 0) openParts.push(`${oS} Open S`);
      if (openParts.length) {
        parts.push(`<span class="af-open">${esc(openParts.join(", "))}</span>`);
      } else if (maxA > 0) {
        parts.push(`<span>Full</span>`);
      }
      if (info.topTierCount > 0) {
        parts.push(`<span class="af-top">${info.topTierCount}× T1–T2</span>`);
      }
    }
    if (info.unidentified) parts.push(`<span class="af-top">Unidentified</span>`);
    if (isMutated) parts.push(`<span class="af-top">Mutated</span>`);
    if (isSanctified) parts.push(`<span class="af-warn">Sanctified</span>`);
    else if (isMirrored) parts.push(`<span class="af-warn">Mirrored</span>`);
    else if (isDoubleCorrupted) parts.push(`<span class="af-warn">Twice Corrupted</span>`);
    else if (isCorrupted) parts.push(`<span class="af-warn">Corrupted</span>`);

    stripEl.innerHTML = parts.join(`<span class="af-sep">·</span>`);
    stripEl.title = info.parsedMods.map(pm => `${pm.kind[0]}${pm.tier ? ` T${pm.tier}` : ""} "${pm.name}"`).join(" · ");
    stripEl.className = "affix-inline show";
    return info;
  }

  function isCraftPillEligible(raw, parsedItem, affixInfo) {
    if (!parsedItem) return false;
    const rar = String(parsedItem.rarity || "").toLowerCase();
    if (rar !== "normal" && rar !== "magic" && rar !== "rare") return false;
    if (parsedItem.corrupted || parsedItem.doubleCorrupted || parsedItem.sanctified || parsedItem.mirrored || parsedItem.unidentified
      || affixInfo.corrupted || affixInfo.doubleCorrupted || affixInfo.sanctified || affixInfo.mirrored || affixInfo.unidentified) {
      return false;
    }
    if (rar === "normal" || rar === "magic") return true;
    if (affixInfo.hasUnrevealedDesecrated) return true;
    if (affixInfo.hasAdvancedTiers) {
      return (affixInfo.openPrefixes > 0 || affixInfo.openSuffixes > 0);
    }
    const modList = Array.isArray(parsedItem.modLines) ? parsedItem.modLines : (Array.isArray(parsedItem.mods) ? parsedItem.mods : []);
    const expMods = modList.filter(m => {
      const cat = String((m && m.category) || "explicit").toLowerCase();
      return cat === "explicit" || cat === "desecrated" || cat === "fractured";
    }).length;
    const maxTotal = affixInfo.isJewel ? 4 : 6;
    return expMods < maxTotal;
  }

  // ---- Render Gear Mods Tab Content ----
  function renderGearModsDrawer(parsedItem, affixInfo) {
    const modList = (parsedItem && (Array.isArray(parsedItem.modLines) ? parsedItem.modLines : parsedItem.mods)) || [];
    const tierLookup = (affixInfo && Array.isArray(affixInfo.parsedMods)) ? affixInfo.parsedMods : [];
    if (!modList.length && !tierLookup.length) {
      modsCountLabel = 0;
      modsTabEl.style.display = "none";
      modsDrawerEl.innerHTML = "";
      updateTabLabels();
      return;
    }
    const rows = modList.map(m => {
      const line = typeof m === "string" ? m : (m.line || m.text || m.rawLine || "");
      const cat = typeof m === "string" ? "explicit" : String(m.category || "explicit").toLowerCase();
      const catCls = cat === "mutated" ? "mut" : (cat === "desecrated" ? "des" : (cat === "implicit" ? "imp" : (cat === "fractured" ? "frac" : (cat === "rune" ? "rune" : ""))));
      const catLbl = cat === "mutated" ? "MUT" : (cat === "desecrated" ? "DES" : (cat === "implicit" ? "IMP" : (cat === "fractured" ? "FRAC" : (cat === "rune" ? "RUNE" : (cat === "enchant" ? "ENC" : "EXP")))));
      return `<div class="ws-mod-row">
        <span class="mcat ${catCls}">${catLbl}</span>
        <span style="flex:1;min-width:0;color:var(--text);line-height:1.3;">${esc(line)}</span>
      </div>`;
    }).join("");

    const tiersNote = tierLookup.length
      ? `<div style="font-family:'JetBrains Mono',monospace;font-size:8.6px;color:var(--muted);padding-bottom:2px;">${esc(tierLookup.map(t => `${t.kind[0]}${t.tier ? ` T${t.tier}` : ""} ${t.name}`).join(" · "))}</div>`
      : "";

    modsDrawerEl.innerHTML = `${tiersNote}<div class="mods-view-list">${rows}</div>`;
    modsCountLabel = modList.length;
    modsTabEl.style.display = "inline-flex";
    updateTabLabels();
  }

  // ---- Craft Odds Drawer (Client-Side Filter Chips, Flat Obsidian + 2px Rose Left Rail) ----
  function formatActionEvLine(act) {
    if (!act) return { title: "No eligible craft actions", sub: "" };
    const dps = fin(act.evDpsPct, 0);
    const ehp = fin(act.evEhpPct, 0);
    const hit = fin(act.hitChancePct, 0);
    const evParts = [];
    if (Math.abs(dps) >= 0.05 || Math.abs(ehp) < 0.05) evParts.push(`E[${fmtPct(dps)} DPS]`);
    if (Math.abs(ehp) >= 0.1) evParts.push(`E[${fmtPct(ehp)} eHP]`);
    const costStr = fmtExCost(act.costEx, act.costDiv);
    const subParts = [evParts.join(" · "), `${Math.round(hit)}% hit`];
    if (costStr) subParts.push(costStr);
    return {
      title: act.name || "Craft Action",
      isBest: true,
      sub: subParts.join(" · ")
    };
  }

  function selectCraftView(data, filterKey) {
    const actions = Array.isArray(data.actions) ? data.actions : [];
    const groups = Array.isArray(data.groups) ? data.groups : [];
    const wt = data.whittlingTarget || null;

    const findAct = (...ids) => {
      for (const id of ids) {
        const hit = actions.find(a => a.id === id);
        if (hit) return hit;
      }
      return null;
    };

    let matchedAction = actions[0] || null;
    let minLvl = 1;
    let filteredGroups = [];
    let isWhittleView = false;

    if (filterKey === "exalt") {
      matchedAction = findAct("exalt", "augment", "transmute", "alchemy", "regal") || actions[0] || null;
      filteredGroups = groups.filter(g => g.pool === "normal" && (g.canExalt !== false || data.rarity !== "RARE"));
    } else if (filterKey === "gr35") {
      matchedAction = findAct("greater_exalt", "greater_regal", "homog_greater_exalt") || null;
      minLvl = 35;
      filteredGroups = groups.filter(g => g.pool === "normal" && (g.canExalt !== false || data.rarity !== "RARE"));
    } else if (filterKey === "perf50") {
      matchedAction = findAct("perfect_exalt", "perfect_regal") || null;
      minLvl = 50;
      filteredGroups = groups.filter(g => g.pool === "normal" && (g.canExalt !== false || data.rarity !== "RARE"));
    } else if (filterKey === "homog") {
      matchedAction = findAct("homog_greater_exalt", "homogenising_exalt") || null;
      minLvl = matchedAction && matchedAction.minLevel ? matchedAction.minLevel : 1;
      filteredGroups = groups.filter(g => g.pool === "normal" && g.homogenisingMatch);
    } else if (filterKey === "prefix") {
      matchedAction = findAct("sinistral_exalt") || null;
      filteredGroups = groups.filter(g => g.pool === "normal" && g.kind === "Prefix");
    } else if (filterKey === "suffix") {
      matchedAction = findAct("dextral_exalt") || null;
      filteredGroups = groups.filter(g => g.pool === "normal" && g.kind === "Suffix");
    } else if (filterKey === "whittle") {
      isWhittleView = true;
      const chaosActs = actions.filter(a => a.category === "chaos");
      matchedAction = chaosActs[0] || null;
      minLvl = matchedAction && matchedAction.minLevel ? matchedAction.minLevel : 1;
      filteredGroups = groups.filter(g => g.pool === "normal");
    } else if (filterKey === "unveil") {
      const desActs = actions.filter(a => a.category === "desecrate");
      matchedAction = desActs[0] || null;
      minLvl = matchedAction && matchedAction.minLevel ? matchedAction.minLevel : 1;
      const desOnly = groups.filter(g => g.pool === "desecrated");
      filteredGroups = desOnly.length ? desOnly : groups;
    } else {
      matchedAction = actions[0] || null;
      if (matchedAction && matchedAction.category === "desecrate") {
        filteredGroups = groups.filter(g => g.pool === "desecrated" || g.pool === "normal");
      } else {
        filteredGroups = groups.filter(g => g.pool === "normal");
      }
      if (!filteredGroups.length) filteredGroups = groups;
    }

    const rows = [];
    let totalW = 0;
    for (const g of filteredGroups) {
      const tiers = Array.isArray(g.tiers) ? g.tiers.filter(t => fin(t.level, 0) >= minLvl) : [];
      if (minLvl > 1 && !tiers.length) continue;
      let gw = 0;
      let topTier = null;
      if (tiers.length) {
        for (const t of tiers) {
          gw += Math.max(0, fin(t.weight, 1));
          if (!topTier || fin(t.level, 0) > fin(topTier.level, 0) || fin(t.deltaScore, -999) > fin(topTier.deltaScore, -999)) {
            topTier = t;
          }
        }
      } else {
        gw = Math.max(0, fin(g.groupWeight, 1));
      }
      totalW += gw;
      rows.push({
        group: g,
        weight: gw,
        topTierRank: topTier ? fin(topTier.tierRank, g.topTierRank) : fin(g.topTierRank, 0),
        topLevel: topTier ? fin(topTier.level, g.topLevel) : fin(g.topLevel, 0),
        dpsPct: topTier ? fin(topTier.deltaDpsPct, g.maxDeltaDpsPct) : fin(g.maxDeltaDpsPct, 0),
        ehpPct: topTier ? fin(topTier.deltaEhpPct, g.maxDeltaEhpPct) : fin(g.maxDeltaEhpPct, 0),
        score: topTier ? fin(topTier.deltaScore, g.maxDeltaScore) : fin(g.maxDeltaScore, 0),
        text: (topTier && topTier.text) || g.topText || g.label || g.group
      });
    }

    rows.sort((a, b) => (b.score - a.score) || (b.weight - a.weight));
    const topRows = rows.slice(0, 5).map(r => ({
      ...r,
      oddsPct: totalW > 0 ? (r.weight / totalW) * 100 : fin(r.group.oddsPct, 0)
    }));

    return { matchedAction, topRows, totalPool: rows.length, isWhittleView, wt };
  }

  function updateDivineRateFromObj(obj) {
    if (!obj || typeof obj !== "object") return;
    const direct = Number(obj.divinePrice ?? obj.divineRate ?? obj.divRate ?? (obj.buyVsCraft && (obj.buyVsCraft.divRate ?? obj.buyVsCraft.divineRate)));
    if (Number.isFinite(direct) && direct > 1) {
      currentDivRate = direct;
      return;
    }
    if (obj.price && typeof obj.price === "object") {
      const pDiv = Number(obj.price.divinePrice ?? obj.price.divineRate);
      if (Number.isFinite(pDiv) && pDiv > 1) {
        currentDivRate = pDiv;
        return;
      }
      const uEx = Number(obj.price.unitEx ?? obj.price.exalted);
      const uDiv = Number(obj.price.unitDiv ?? obj.price.divine);
      if (Number.isFinite(uEx) && Number.isFinite(uDiv) && uEx > 0 && uDiv > 0.01) {
        const inferred = uEx / uDiv;
        if (inferred >= 10 && inferred <= 5000) currentDivRate = inferred;
      }
    }
    if (Array.isArray(obj.actions)) {
      for (const act of obj.actions) {
        const cEx = Number(act && act.costEx);
        const cDiv = Number(act && act.costDiv);
        if (Number.isFinite(cEx) && Number.isFinite(cDiv) && cEx > 0 && cDiv > 0.002) {
          const inferred = cEx / cDiv;
          if (inferred >= 10 && inferred <= 5000) {
            currentDivRate = inferred;
            return;
          }
        }
      }
    }
  }

  async function refreshPopupBuyVsCraftFromRust(craftData, liveRes, mySeq) {
    if (!craftData || !craftData.ok || !currentRaw || !liveRes || liveRes.ok === false) return;
    const bvcMod = window.OmenModules && window.OmenModules.buyVsCraft;
    if (!bvcMod || typeof bvcMod.extractMarketInfo !== "function") return;
    const mkt = bvcMod.extractMarketInfo(liveRes, currentDivRate);
    if (!mkt.hasMarket || !(mkt.fairEx > 0)) return;
    const slotName = (craftData && craftData.slotName) || activeEquipSlot || null;
    const sig = `${mySeq}|${slotName || ""}|${mkt.fairEx.toFixed(2)}|${mkt.fastEx != null ? mkt.fastEx.toFixed(2) : ""}|${mkt.highEx != null ? mkt.highEx.toFixed(2) : ""}|${mkt.listingCount}`;
    if (sig === bvcSyncSig) return;
    bvcSyncSig = sig;
    const mySync = ++bvcSyncSeq;
    try {
      const payload = {
        rawText: currentRaw,
        slotName,
        mode: "quick",
        includeUpgradeComp: false,
        currentMarketFairEx: mkt.fairEx
      };
      if (mkt.fastEx != null && mkt.fastEx > 0) payload.currentMarketFastEx = mkt.fastEx;
      if (mkt.highEx != null && mkt.highEx > 0) payload.currentMarketHighEx = mkt.highEx;
      if (mkt.confidence) payload.currentMarketConfidence = mkt.confidence;
      if (mkt.listingCount > 0) payload.currentMarketListingCount = mkt.listingCount;
      if (mkt.tradeUrl) payload.currentMarketTradeUrl = mkt.tradeUrl;
      const res = await apiCall("/api/calc/buy-vs-craft", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(payload)
      });
      if (mySeq !== lastSeq || mySync !== bvcSyncSeq) return;
      if (res && res.ok && res.buyVsCraft) {
        updateDivineRateFromObj(res);
        craftData.buyVsCraft = res.buyVsCraft;
        if (activeCraftData === craftData || (activeCraftData && activeCraftData.slotName === craftData.slotName)) {
          activeCraftData.buyVsCraft = res.buyVsCraft;
          renderCraftDrawerContent(activeCraftData);
        }
        if (lastLiveCheckResult && lastLiveCheckResult.ok !== false && valCardEl.classList.contains("show")) {
          renderLiveValuationAndListings(lastLiveCheckResult, false, false);
        }
      }
    } catch (_) {
      if (mySeq === lastSeq && mySync === bvcSyncSeq) bvcSyncSig = "";
    }
  }

  async function fetchBuyVsCraftCompForDrawer(data) {
    if (bvcFetchLoading) return;
    const mySeq = lastSeq;
    bvcFetchLoading = true;
    bvcFetchError = "";
    renderCraftDrawerContent(data);
    try {
      if (currentData && currentData.compare && currentData.compare.parsedItem) {
        await runLivePriceCheck();
        if (mySeq !== lastSeq) return;
        if (lastLiveCheckResult && lastLiveCheckResult.ok !== false) {
          await refreshPopupBuyVsCraftFromRust(activeCraftData || data, lastLiveCheckResult, mySeq);
          if (mySeq !== lastSeq) return;
        } else {
          const vTxt = valCardEl.textContent ? valCardEl.textContent.trim() : "";
          if (vTxt && /unavailable|failed|retry|0 matches/i.test(vTxt)) {
            bvcFetchError = vTxt;
          }
        }
      } else if (currentRaw) {
        const r = await apiCall("/api/calc/buy-vs-craft", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({
            rawText: currentRaw,
            slotName: (data && data.slotName) || activeEquipSlot || null,
            mode: "quick",
            includeUpgradeComp: false
          })
        });
        if (mySeq !== lastSeq) return;
        if (r && r.ok) {
          updateDivineRateFromObj(r);
          if (r.buyVsCraft && data) data.buyVsCraft = r.buyVsCraft;
          if (r.currentMarket) lastLiveCheckResult = r.currentMarket;
          else if (r.marketError || r.rateLimited) {
            const rateTxt = (r.rateLimited && r.retryAfterSec) ? ` (retry in ${r.retryAfterSec}s)` : "";
            bvcFetchError = `${r.marketError || "Live market comp unavailable"}${rateTxt}`;
          }
        } else {
          const rateTxt = (r && r.rateLimited && r.retryAfterSec) ? ` (retry in ${r.retryAfterSec}s)` : "";
          bvcFetchError = `${(r && r.error) || "Live market comp unavailable"}${rateTxt}`;
        }
      }
    } catch (err) {
      if (mySeq === lastSeq) {
        bvcFetchError = String((err && err.message) || err || "Market comp failed");
      }
    } finally {
      if (mySeq === lastSeq) {
        bvcFetchLoading = false;
        renderCraftDrawerContent(activeCraftData || data);
      }
    }
  }

  function renderCraftDrawerContent(data) {
    activeCraftData = data;
    updateDivineRateFromObj(data);
    const bvcMod = window.OmenModules && window.OmenModules.buyVsCraft;
    if (!data || !data.ok) {
      craftDrawerEl.innerHTML = `<div style="font-size:9.8px;color:var(--crimson-text);text-align:center;">${SVG_WARN} ${esc((data && data.error) || "Craft analysis unavailable")}</div>`;
      syncHeight();
      return;
    }
    if (!data.craftable) {
      const lockedVerdict = bvcMod ? bvcMod.computeVerdict(data, lastLiveCheckResult, currentDivRate) : null;
      const lockedBvcHtml = lockedVerdict
        ? bvcMod.renderCardHtml(lockedVerdict, {
          compact: true,
          divineRate: currentDivRate,
          showFetchComp: !lockedVerdict.hasMarketComp && (!!actionState.showLiveCheck || currentArchetype === "craft_base"),
          fetchLabel: "Fetch Market Comp",
          loading: bvcFetchLoading,
          errorMsg: bvcFetchError
        })
        : `<div style="font-size:9.8px;color:var(--text-2);text-align:center;">${esc(data.lockReason || "Item cannot be crafted further.")}</div>`;
      craftDrawerEl.innerHTML = lockedBvcHtml;
      const lockedFetchBtn = craftDrawerEl.querySelector('[data-action="fetch-comp"]');
      if (lockedFetchBtn) lockedFetchBtn.onclick = () => fetchBuyVsCraftCompForDrawer(data);
      syncHeight();
      return;
    }

    const actions = Array.isArray(data.actions) ? data.actions : [];
    const groups = Array.isArray(data.groups) ? data.groups : [];
    const hasNormal = groups.some(g => g.pool === "normal");
    const hasGr35 = groups.some(g => g.pool === "normal" && Array.isArray(g.tiers) && g.tiers.some(t => fin(t.level, 0) >= 35));
    const hasPerf50 = groups.some(g => g.pool === "normal" && Array.isArray(g.tiers) && g.tiers.some(t => fin(t.level, 0) >= 50));
    const hasHomog = groups.some(g => g.pool === "normal" && g.homogenisingMatch);
    const hasPrefix = groups.some(g => g.pool === "normal" && g.kind === "Prefix");
    const hasSuffix = groups.some(g => g.pool === "normal" && g.kind === "Suffix");
    const hasWhittle = actions.some(a => a.category === "chaos") || !!data.whittlingTarget;
    const hasUnveil = actions.some(a => a.category === "desecrate") || groups.some(g => g.pool === "desecrated");

    const chipsDef = [
      { id: "exalt", label: data.rarity === "MAGIC" ? "Aug/Reg" : (data.rarity === "NORMAL" ? "Alch/Tr" : "Exalt"), ok: hasNormal },
      { id: "gr35", label: "Gr. 35+", ok: hasGr35 },
      { id: "perf50", label: "Perf. 50+", ok: hasPerf50 },
      { id: "homog", label: "Homog.", ok: hasHomog },
      { id: "prefix", label: "Prefix", ok: hasPrefix },
      { id: "suffix", label: "Suffix", ok: hasSuffix },
      { id: "whittle", label: "Whittle", ok: hasWhittle },
      { id: "unveil", label: "Unveil", ok: hasUnveil }
    ];

    const view = selectCraftView(data, activeCraftFilter);
    const evLine = formatActionEvLine(view.matchedAction);
    const isWeighted = String(data.weightMode || "").toLowerCase() === "weighted";
    const weightBadge = isWeighted
      ? `<span class="weight-pill" title="Community PoE 2 spawn weights active">Weighted</span>`
      : `<span class="weight-pill est" title="Exact eligibility pool — uniform tier weights (est.)">Est. Pool</span>`;

    const bvcVerdict = bvcMod ? bvcMod.computeVerdict(data, lastLiveCheckResult, currentDivRate) : null;
    const bvcHtml = bvcVerdict
      ? bvcMod.renderCardHtml(bvcVerdict, {
        compact: true,
        divineRate: currentDivRate,
        showFetchComp: !bvcVerdict.hasMarketComp && (!!actionState.showLiveCheck || currentArchetype === "craft_base"),
        fetchLabel: "Fetch Market Comp",
        loading: bvcFetchLoading,
        errorMsg: bvcFetchError
      })
      : "";

    let whittleHtml = "";
    const wt = view.wt;
    const actBrick = view.matchedAction && view.matchedAction.brickWarning;
    const isWhittleUncertain = Boolean(data.whittlingUncertain);
    if (wt && (wt.brickWarning || view.isWhittleView || actBrick || isWhittleUncertain)) {
      const isBrick = !!(wt.brickWarning || actBrick);
      const lossTxt = Math.abs(fin(wt.dpsLossPct, 0)) >= 0.1
        ? ` (${fmtPct(-Math.abs(fin(wt.dpsLossPct, 0)))} DPS)`
        : (Math.abs(fin(wt.ehpLossPct, 0)) >= 0.1 ? ` (${fmtPct(-Math.abs(fin(wt.ehpLossPct, 0)))} eHP)` : "");
      const msg = wt.brickReason
        || (view.matchedAction && view.matchedAction.warning)
        || `Whittling erases "${wt.name || wt.text}" (ilvl ${wt.level || "?"})${lossTxt}`;
      const uncBadge = isWhittleUncertain ? `<span class="craft-whittle-badge">Uncertain</span>` : "";
      whittleHtml = `<div class="craft-whittle-bar ${isBrick ? "brick" : ""}">${isBrick ? `${SVG_WARN} Brick Risk: ` : `${SVG_SCISSORS} Whittle Target: `}${esc(msg)}${uncBadge}</div>`;
    }
    if (isWhittleUncertain) {
      whittleHtml += `<div class="craft-whittle-bar uncertain">${SVG_WARN} Whittling target uncertain — copy with Ctrl+Alt+C for exact mod ilvls</div>`;
    }

    let bpHtml = "";
    if (Array.isArray(data.ilvlBreakpoints) && data.ilvlBreakpoints.length) {
      const bp = data.ilvlBreakpoints[0];
      bpHtml = `<div class="craft-whittle-bar">${SVG_ARROW_UP} ${esc(bp.summary || `ilvl ${data.itemLevel} → ${bp.text || bp.affix} unlocks @ ilvl ${bp.level}`)}</div>`;
    }

    const rowsHtml = view.topRows.length
      ? view.topRows.map(r => {
          const g = r.group;
          const isP = String(g.kind || "").toLowerCase() === "prefix";
          const isDes = g.pool === "desecrated";
          const label = g.label || r.text || g.group;
          const tierTxt = r.topTierRank > 0 ? `T${r.topTierRank}` : `L${r.topLevel}`;
          const oddsTxt = `${r.oddsPct >= 10 ? r.oddsPct.toFixed(0) : r.oddsPct.toFixed(1)}%`;
          let deltaTxt = "0.0%";
          let deltaCls = "neu";
          if (Math.abs(r.dpsPct) >= 0.05 && Math.abs(r.dpsPct) >= Math.abs(r.ehpPct) * 0.7) {
            deltaTxt = `${fmtPct(r.dpsPct)} DPS`;
            deltaCls = r.dpsPct > 0 ? "" : "neg";
          } else if (Math.abs(r.ehpPct) >= 0.05) {
            deltaTxt = `${fmtPct(r.ehpPct)} eHP`;
            deltaCls = r.ehpPct > 0 ? "" : "neg";
          }
          return `<div class="craft-row" title="${esc(r.text)} (ilvl ${r.topLevel}${isDes ? ", Desecrated" : ""})">
            <span class="ps-dot ${isP ? "p" : "s"}${isDes ? " des" : ""}">${isP ? "P" : "S"}</span>
            <span class="cr-name">${esc(label)}</span>
            <span class="cr-tier">${esc(tierTxt)}</span>
            <span class="cr-odds">${esc(oddsTxt)}</span>
            <span class="cr-delta ${deltaCls}">${esc(deltaTxt)}</span>
          </div>`;
        }).join("")
      : `<div style="font-size:9.4px;color:var(--muted);text-align:center;padding:4px 0;">No eligible rollable families for this filter.</div>`;

    const noteParts = [`${view.totalPool} families`];
    if (data.inferredAffixes) noteParts.push("inferred (Ctrl+Alt+C = exact)");
    else if (data.elapsedMs) noteParts.push(`${data.cached ? "cached" : `${data.elapsedMs}ms`}`);

    craftDrawerEl.innerHTML = `
      <div class="craft-best-row">
        <div style="min-width:0;">
          <div class="craft-best-txt">${evLine.isBest ? `${SVG_STAR} ` : ""}${esc(evLine.title)}</div>
          ${evLine.sub ? `<div class="craft-best-sub">${esc(evLine.sub)}</div>` : ""}
        </div>
        ${weightBadge}
      </div>
      ${bvcHtml}
      ${whittleHtml}
      ${bpHtml}
      <div class="craft-chips">
        ${chipsDef.map(c => `<button type="button" class="c-chip ${activeCraftFilter === c.id ? "active" : ""}" data-cf="${c.id}" ${c.ok ? "" : "disabled"}>${esc(c.label)}</button>`).join("")}
      </div>
      <div class="craft-list">${rowsHtml}</div>
      <div class="craft-ftr">
        <span class="craft-note">${esc(noteParts.join(" · "))}</span>
        <div style="display:flex;gap:5px;align-items:center;">
          <button id="popOpenCraftStudioBtn" type="button" class="craft-lab-btn" title="Open in Tab 5 Craft Studio (Emulator, Calculator &amp; Simulator)"><span>Craft Studio</span>${SVG_EXT}</button>
          <button id="popOpenCraftLabBtn" type="button" class="craft-lab-btn"><span>Craft Lab</span>${SVG_EXT}</button>
        </div>
      </div>
    `;

    const bvcFetchBtn = craftDrawerEl.querySelector('[data-action="fetch-comp"]');
    if (bvcFetchBtn) bvcFetchBtn.onclick = () => fetchBuyVsCraftCompForDrawer(data);
    craftDrawerEl.querySelectorAll("[data-cf]").forEach(btn => {
      btn.onclick = () => {
        const nextF = btn.dataset.cf;
        activeCraftFilter = (activeCraftFilter === nextF) ? "best" : nextF;
        renderCraftDrawerContent(data);
      };
    });
    const studioBtn = document.getElementById("popOpenCraftStudioBtn");
    if (studioBtn) {
      studioBtn.onclick = async () => {
        const raw = currentRaw;
        if (!raw) return;
        try {
          await fetch(`${API_BASE}/api/action`, {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({ action: "open_craft_studio", rawText: raw, ts: Date.now() })
          });
        } catch (_) {}
      };
    }
    const labBtn = document.getElementById("popOpenCraftLabBtn");
    if (labBtn) labBtn.onclick = () => openMainCraftLab(data.slotName || activeEquipSlot || "");
    syncHeight();
  }

  async function ensureCraftAnalysisLoaded(seq, slotName) {
    const key = `${seq}|${slotName || ""}`;
    if (craftCache.has(key)) {
      const cached = craftCache.get(key);
      renderCraftDrawerContent(cached);
      if (lastLiveCheckResult && lastLiveCheckResult.ok !== false) {
        renderLiveValuationAndListings(lastLiveCheckResult, false, false);
        refreshPopupBuyVsCraftFromRust(cached, lastLiveCheckResult, seq);
      }
      return cached;
    }
    craftDrawerEl.innerHTML = `<div style="display:flex;flex-direction:column;gap:4px;padding:2px 0;" aria-busy="true">
      <div style="font-size:9.4px;color:var(--rose-soft);text-align:center;">Simulating rollable affix pool in PoB2…</div>
      <div class="omen-skeleton pop-skel-row"></div>
      <div class="omen-skeleton pop-skel-row"></div>
      <div class="omen-skeleton pop-skel-row"></div>
    </div>`;
    syncHeight();
    try {
      const res = await apiCall("/api/calc/craft-analysis", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ rawText: currentRaw, slotName: slotName || null, mode: "quick" })
      });
      if (seq !== lastSeq) return null;
      craftCache.set(key, res);
      if (craftCache.size > 16) {
        const firstKey = craftCache.keys().next().value;
        if (firstKey !== undefined) craftCache.delete(firstKey);
      }
      renderCraftDrawerContent(res);
      if (lastLiveCheckResult && lastLiveCheckResult.ok !== false) {
        renderLiveValuationAndListings(lastLiveCheckResult, false, false);
        refreshPopupBuyVsCraftFromRust(res, lastLiveCheckResult, seq);
      }
      return res;
    } catch (e) {
      if (seq !== lastSeq) return null;
      craftDrawerEl.innerHTML = `<div style="font-size:9.8px;color:var(--crimson-text);text-align:center;">${SVG_WARN} ${esc(String(e || "Craft analysis failed"))}</div>`;
      syncHeight();
      return null;
    }
  }

  // ---- Price-Check History Tab (`GET /api/price-history`) ----
  function applyQuickListMode(rawTag, fallbackDisplay, mode) {
    return CS.buildQuickListBoTag(fallbackDisplay, { rawTag, mode });
  }

  async function loadPriceHistoryDrawer() {
    historyDrawerEl.innerHTML = `<div style="display:flex;flex-direction:column;gap:4px;" aria-busy="true">
      <div class="omen-skeleton pop-skel-row"></div>
      <div class="omen-skeleton pop-skel-row"></div>
    </div>`;
    syncHeight();

    let entries = [];
    try {
      const r = await apiCall("/api/price-history");
      if (Array.isArray(r)) entries = r;
      else if (r && Array.isArray(r.history)) entries = r.history;
      else if (r && Array.isArray(r.entries)) entries = r.entries;
      else if (r && Array.isArray(r.items)) entries = r.items;
    } catch (_) {}

    // Merge local session checks if backend history is empty or missing most recent entry
    if (!entries.length && sessionHistory.length) {
      entries = sessionHistory.slice();
    }

    if (!entries.length) {
      historyDrawerEl.innerHTML = `<div style="font-size:9.6px;color:var(--muted);text-align:center;padding:6px 0;">No session price checks yet. Run Live Price Check on an item to record history.</div>`;
      syncHeight();
      return;
    }

    historyDrawerEl.innerHTML = `<div class="hist-list">${entries.slice(0, 15).map((h, idx) => {
      const nm = h.itemName || h.name || h.title || h.baseName || "Item";
      const subBase = (h.baseName && h.baseName !== nm) ? ` · ${h.baseName}` : "";
      const fair = h.fairDisplay || h.priceDisplay || h.medianPriceDisplay || h.priceLabel || "—";
      const verdict = h.verdict ? prettyVerdict(h.verdict) : "";
      const vCol = h.verdict ? verdictStyle(h.verdict) : "var(--text-2)";
      const ago = h.ageLabel || fmtAgo(h.tsMs || h.timestamp || h.checkedAt || h.ts || h.createdAt);
      const copyTag = applyQuickListMode(h.fairTag || h.quickListTag || "", fair, quickListMode);
      const tUrl = h.tradeUrl || h.url || "";
      return `<div class="hist-row">
        <div class="hist-main">
          <div class="hist-name" title="${esc(nm + subBase)}">${esc(nm)}</div>
          <div class="hist-sub">
            ${verdict ? `<span class="hist-verdict" style="color:${vCol};">${esc(verdict)}</span>` : ""}
            <span class="hist-price">${esc(fair)}</span>
            ${ago ? `<span>${esc(ago)}</span>` : ""}
          </div>
        </div>
        <div class="hist-acts">
          ${copyTag ? `<button type="button" class="mini-btn hist-copy-btn" data-hcopy="${esc(copyTag)}" title="${esc(copyTag)}">Copy ${esc(quickListMode)}</button>` : ""}
          ${tUrl ? `<button type="button" class="mini-btn hist-trade-btn" data-hidx="${idx}" data-hurl="${esc(tUrl)}">Trade 2</button>` : ""}
        </div>
      </div>`;
    }).join("")}</div>`;

    historyDrawerEl.querySelectorAll(".hist-copy-btn").forEach(btn => {
      btn.onclick = async () => {
        const tag = btn.dataset.hcopy || "";
        if (!tag) return;
        const ok = await copyTextSafe(tag);
        if (ok) {
          const orig = btn.textContent;
          btn.textContent = "Copied";
          btn.style.color = "var(--emerald-text)";
          setTimeout(() => { btn.textContent = orig; btn.style.color = ""; }, 1400);
        }
      };
    });
    historyDrawerEl.querySelectorAll(".hist-trade-btn").forEach(btn => {
      btn.onclick = () => {
        const u = btn.dataset.hurl;
        if (u) openTradeUrl(u);
      };
    });
    syncHeight();
  }

  priceTabEl.onclick = () => setOpenDrawer("price");
  craftTabEl.onclick = async () => {
    const willOpen = openDrawer !== "craft";
    setOpenDrawer("craft");
    if (willOpen) {
      await ensureCraftAnalysisLoaded(lastSeq, activeEquipSlot || (activeCraftData && activeCraftData.slotName) || "");
    }
  };
  historyTabEl.onclick = async () => {
    const willOpen = openDrawer !== "history";
    setOpenDrawer("history");
    if (willOpen) await loadPriceHistoryDrawer();
  };
  modsTabEl.onclick = () => setOpenDrawer("mods");

  // ---- Exact-Stat Filter Top Toggle Pills ----
  function syncFilterTogglePills() {
    const stBtn = document.getElementById("pfStatusBtn");
    stBtn.textContent = pfStatusMode === "securable" ? "Instant Buyout" : "All Online";
    stBtn.classList.toggle("active", pfStatusMode === "securable");

    const cBtn = document.getElementById("pfCorruptBtn");
    cBtn.textContent = pfCorrupted === null ? "Corrupted: Any" : (pfCorrupted ? "Corrupted: Yes" : "Corrupted: No");
    cBtn.classList.toggle("active", pfCorrupted === false);
    cBtn.classList.toggle("warn-active", pfCorrupted === true);

    const sBtn = document.getElementById("pfSancBtn");
    sBtn.textContent = pfSanctified ? "Sanctified: Yes" : "Sanctified: Any";
    sBtn.classList.toggle("active", pfSanctified === true);

    const aeBtn = document.getElementById("pfAnyExpBtn");
    aeBtn.classList.toggle("active", pfAnyExplicit);

    const ilvlInp = document.getElementById("pfIlvlInp");
    ilvlInp.value = pfIlvlMin != null ? String(pfIlvlMin) : "";
  }

  document.getElementById("pfStatusBtn").onclick = () => {
    pfStatusMode = pfStatusMode === "securable" ? "available" : "securable";
    syncFilterTogglePills();
    clearLivePriceResults();
  };
  document.getElementById("pfCorruptBtn").onclick = () => {
    pfCorrupted = pfCorrupted === null ? false : (pfCorrupted === false ? true : null);
    syncFilterTogglePills();
    clearLivePriceResults();
  };
  document.getElementById("pfSancBtn").onclick = () => {
    pfSanctified = pfSanctified ? null : true;
    syncFilterTogglePills();
    clearLivePriceResults();
  };
  document.getElementById("pfAnyExpBtn").onclick = () => {
    pfAnyExplicit = !pfAnyExplicit;
    syncFilterTogglePills();
    clearLivePriceResults();
  };
  document.getElementById("pfIlvlInp").oninput = (e) => {
    const rawVal = String(e.target.value || "").trim();
    const n = rawVal ? Number(rawVal) : NaN;
    pfIlvlMin = Number.isFinite(n) && n > 0 ? Math.floor(n) : null;
    clearLivePriceResults();
  };

  function clearLivePriceResults() {
    listingsSeq++;
    lastLiveCheckResult = null;
    bvcFetchError = "";
    bvcSyncSig = "";
    bvcSyncSeq++;
    valCardEl.classList.remove("show");
    valCardEl.innerHTML = "";
    listingsEl.classList.remove("show");
    listingsEl.innerHTML = "";
    listingsBtn.disabled = false;
    listingsBtn.textContent = "LIVE PRICE CHECK";
    if (activeCraftData) {
      renderCraftDrawerContent(activeCraftData);
    } else {
      syncHeight();
    }
  }

  // ---- Render Fast / Fair / High Valuation Band + Quick-List + 10 Live Listings ----
  function renderLiveValuationAndListings(r, recordHistory = true, syncCraftDrawer = true) {
    lastLiveCheckResult = r;
    updateDivineRateFromObj(r);
    const listings = Array.isArray(r && r.listings) ? r.listings : [];
    const fastDisp = (r && r.fastDisplay) || (r && r.minPriceDisplay) || (listings[0] && listings[0].display) || "—";
    const fairDisp = (r && r.fairDisplay) || (r && r.medianPriceDisplay) || (listings[Math.floor(listings.length / 2)] && listings[Math.floor(listings.length / 2)].display) || fastDisp;
    const highDisp = (r && r.highDisplay) || (listings[Math.min(listings.length - 1, Math.floor(listings.length * 0.75))] && listings[Math.min(listings.length - 1, Math.floor(listings.length * 0.75))].display) || fairDisp;

    const fastTag = applyQuickListMode(r && r.fastTag, fastDisp, quickListMode);
    const fairTag = applyQuickListMode(r && r.fairTag, fairDisp, quickListMode);
    const highTag = applyQuickListMode(r && r.highTag, highDisp, quickListMode);

    const uniqueSellers = r && (r.sellerCount ?? r.uniqueSellers) != null
      ? Number(r.sellerCount ?? r.uniqueSellers)
      : new Set(listings.map(l => (l.seller || l.accountName || "").toLowerCase()).filter(Boolean)).size || listings.length;
    const instantCnt = r && (r.instantCount ?? r.instantBuyoutCount) != null
      ? Number(r.instantCount ?? r.instantBuyoutCount)
      : listings.filter(l => l.instantBuyout).length;

    let confRaw = String((r && r.confidence) || "").trim();
    if (!confRaw) {
      confRaw = uniqueSellers >= 6 ? "High" : (uniqueSellers >= 3 ? "Med" : "Low");
    }
    const confLo = confRaw.toLowerCase();
    const confCls = confLo.startsWith("h") ? "high" : (confLo.startsWith("m") ? "med" : "low");
    const confLbl = confLo.startsWith("h") ? "High" : (confLo.startsWith("m") ? "Med" : "Low");

    const fixerMsg = typeof (r && r.priceFixerWarning) === "string"
      ? r.priceFixerWarning.trim()
      : ((r && r.priceFixerWarning === true) ? "Possible price-fixing detected on lowest listings" : "");
    const fixerHtml = fixerMsg
      ? `<div class="fixer-warn">${SVG_WARN} ${esc(fixerMsg)}</div>`
      : "";

    const bvcMod = window.OmenModules && window.OmenModules.buyVsCraft;
    const parsedForMini = currentData && currentData.compare && currentData.compare.parsedItem;
    const isCraftableMini = Boolean(
      activeCraftData ||
      (craftTabEl.style.display !== "none" && parsedForMini && /^(rare|magic|normal)$/i.test(String(parsedForMini.rarity || "")))
    );
    let bvcMiniHtml = "";
    if (bvcMod && isCraftableMini) {
      const miniVerdict = activeCraftData
        ? bvcMod.computeVerdict(activeCraftData, r, currentDivRate)
        : { verdict: "HOLD_OR_CRAFT", badgeLabel: "CRAFT / COMPARE", badgeClass: "is-hold" };
      bvcMiniHtml = bvcMod.renderMiniStripHtml(miniVerdict, { linkLabel: "Craft Odds" });
    }

    valCardEl.innerHTML = `
      <div class="val-band">
        <div class="val-tier">
          <span class="val-tier-lbl">Fast</span>
          <span class="val-tier-px">${esc(fastDisp)}</span>
        </div>
        <div class="val-tier fair">
          <span class="val-tier-lbl">Fair</span>
          <span class="val-tier-px">${esc(fairDisp)}</span>
        </div>
        <div class="val-tier">
          <span class="val-tier-lbl">High</span>
          <span class="val-tier-px">${esc(highDisp)}</span>
        </div>
      </div>
      <div class="val-meta">
        <div class="val-meta-left">
          <span class="conf-badge ${confCls}">${esc(confLbl)}</span>
          <span>${uniqueSellers} seller${uniqueSellers === 1 ? "" : "s"} · ${instantCnt} instant${r && r.cached ? " · cached" : ""}</span>
        </div>
        ${r && r.tradeUrl ? `<button type="button" class="link-btn" id="valOpenTradeBtn"><span>Trade 2</span>${SVG_EXT}</button>` : ""}
      </div>
      ${fixerHtml}
      <div class="quick-list-bar">
        <button type="button" class="ql-mode-btn" id="qlModeToggle" title="Toggle stash note prefix (~b/o vs ~price)">${esc(quickListMode)}</button>
        <button type="button" class="ql-copy-btn" data-qltag="${esc(fastTag)}" ${fastTag ? "" : "disabled"} title="${esc(fastTag)}">Copy Fast</button>
        <button type="button" class="ql-copy-btn fair" data-qltag="${esc(fairTag)}" ${fairTag ? "" : "disabled"} title="${esc(fairTag)}">Copy Fair</button>
        <button type="button" class="ql-copy-btn" data-qltag="${esc(highTag)}" ${highTag ? "" : "disabled"} title="${esc(highTag)}">Copy High</button>
      </div>
      ${bvcMiniHtml}
      <div id="qlFeedback" class="ql-feedback"></div>
    `;
    valCardEl.classList.add("show");

    if (fairDisp && fairDisp !== "—") {
      setTextWithTitle("popPrice", `Fair ${fairDisp} (${fastDisp} – ${highDisp})`);
    }

    const openBtn = document.getElementById("valOpenTradeBtn");
    if (openBtn && r && r.tradeUrl) openBtn.onclick = () => openTradeUrl(r.tradeUrl);

    const modeBtn = document.getElementById("qlModeToggle");
    if (modeBtn) {
      modeBtn.onclick = () => {
        quickListMode = quickListMode === "~b/o" ? "~price" : "~b/o";
        renderLiveValuationAndListings(r, false, false);
      };
    }

    const miniCraftBtn = valCardEl.querySelector('[data-action="open-craft-odds"]');
    if (miniCraftBtn) {
      miniCraftBtn.onclick = async () => {
        if (openDrawer !== "craft") setOpenDrawer("craft");
        await ensureCraftAnalysisLoaded(lastSeq, activeEquipSlot || (activeCraftData && activeCraftData.slotName) || "");
      };
    }

    valCardEl.querySelectorAll("[data-qltag]").forEach(btn => {
      btn.onclick = async () => {
        const tag = btn.dataset.qltag || "";
        if (!tag) return;
        const ok = await copyTextSafe(tag);
        const fb = document.getElementById("qlFeedback");
        if (ok && fb) {
          clearTimeout(qlFeedbackTimer);
          fb.textContent = `Copied ${tag}`;
          fb.classList.add("show");
          qlFeedbackTimer = setTimeout(() => fb.classList.remove("show"), 1800);
          syncHeight();
        }
      };
    });

    // Render up to 10 Live Listings with Instant, ilvl, sockets, Sanctified, age, Whisper copy
    if (listings.length) {
      if (!iconWrapEl.classList.contains("show")) {
        const listIcon = listings.find(l => l && l.iconUrl)?.iconUrl;
        if (listIcon) applyIconUrl(listIcon);
      }
      const top10 = listings.slice(0, 10);
      const statusLbl = r && r.usedStatus === "available" && pfStatusMode === "securable"
        ? "All Online (fallback)"
        : ((r && r.usedStatus === "available") || pfStatusMode === "available" ? "All Online" : "Instant Buyout");
      listingsEl.innerHTML = `
        <div class="listings-hdr">
          <span>Live Listings (${top10.length} of ${r.total || top10.length})</span>
          <span style="color:var(--muted);">${esc(statusLbl)}</span>
        </div>
        <div class="listings-list">
          ${top10.map((l, idx) => {
            const badges = [];
            const sockCnt = Number(l.sockets ?? l.runeSockets ?? 0);
            if (l.instantBuyout) badges.push(`<span class="l-tag instant">Instant</span>`);
            if (l.ilvl > 0) badges.push(`<span class="l-tag">i${l.ilvl}</span>`);
            if (sockCnt > 0) badges.push(`<span class="l-tag">${sockCnt}S</span>`);
            if (l.sanctified) badges.push(`<span class="l-tag sanc">Sanc</span>`);
            if (l.corrupted) badges.push(`<span class="l-tag corr">Corr</span>`);
            if (!badges.length && l.itemName) {
              badges.push(`<span style="color:var(--text-2);overflow:hidden;text-overflow:ellipsis;white-space:nowrap;">${esc(l.itemName)}</span>`);
            }
            return `<div class="listing-row">
              <span class="listing-price">${esc(l.display || "—")}</span>
              <span class="listing-badges">${badges.join("")}</span>
              <span class="listing-age">${esc(l.ageLabel || "")}</span>
              ${l.whisper ? `<button type="button" class="whisper-btn" data-widx="${idx}">Whisper</button>` : ""}
            </div>`;
          }).join("")}
        </div>
      `;
      listingsEl.classList.add("show");
      listingsEl.querySelectorAll(".whisper-btn").forEach(btn => {
        btn.onclick = async () => {
          const l = top10[Number(btn.dataset.widx)];
          if (!l || !l.whisper) return;
          const ok = await copyTextSafe(l.whisper);
          if (ok) {
            btn.classList.add("copied");
            btn.textContent = "Copied";
            setTimeout(() => { btn.classList.remove("copied"); btn.textContent = "Whisper"; }, 1400);
          }
        };
      });
    } else {
      listingsEl.classList.remove("show");
      listingsEl.innerHTML = "";
    }

    // Record in local session history cache
    if (recordHistory) {
      const parsed = currentData && currentData.compare && currentData.compare.parsedItem;
      const histName = (parsed && (parsed.title || parsed.name || parsed.baseName)) || document.getElementById("popName").textContent || "Item";
      const histVerdict = document.getElementById("popVerdict").textContent || "";
      sessionHistory.unshift({
        itemName: histName,
        verdict: histVerdict,
        fairDisplay: fairDisp,
        fairTag,
        tradeUrl: (r && r.tradeUrl) || "",
        timestamp: Date.now()
      });
      if (sessionHistory.length > 20) sessionHistory.length = 20;
    }

    if (syncCraftDrawer && activeCraftData) {
      renderCraftDrawerContent(activeCraftData);
      refreshPopupBuyVsCraftFromRust(activeCraftData, r, lastSeq);
    } else {
      syncHeight();
    }
  }

  // ---- Slot Delta Renderer (2-Column Tabular KPI Grid + Confirmed Bug Fixes!) ----
  function renderSlotDelta(rawDelta) {
    const vEl = document.getElementById("popVerdict");
    const sEl = document.getElementById("popSlotLbl");
    const wEl = document.getElementById("popWarnings");
    const fEl = document.getElementById("popFairBanner");
    const dEl = document.getElementById("popDeltas");

    const cmp = currentData && currentData.compare;
    const parsedItem = cmp && cmp.parsedItem;
    const isUnidentifiedPre = CS.isUnidentifiedCompare(rawDelta, parsedItem, currentRaw);

    // Handle UNIDENTIFIED cleanly in amber even when PoB2 returns no slot delta!
    if (isUnidentifiedPre) {
      card.className = "pop-card rarity-caution";
      vEl.textContent = "UNIDENTIFIED";
      vEl.classList.remove("is-blocked");
      vEl.classList.add("is-unid");
      vEl.style.color = "#e6b973";
      setTextWithTitle(sEl, (rawDelta && rawDelta.slotName) ? `→ ${rawDelta.slotName}` : "");
      wEl.className = "warn-banner caution";
      wEl.style.display = "block";
      wEl.innerHTML = `<div>${SVG_WARN} UNIDENTIFIED — Identify in-game before comparing</div>`;
      fEl.style.display = "none";
      fEl.innerHTML = "";
      const unidKpis = [];
      if (parsedItem && parsedItem.itemLevel > 0) unidKpis.push({ lbl: "Item Level", val: `${parsedItem.itemLevel}`, cls: "brass" });
      if (parsedItem && parsedItem.sockets > 0) unidKpis.push({ lbl: "Sockets", val: `${parsedItem.sockets}S`, cls: "steel" });
      const tierM = String(currentRaw || "").match(/Unidentified\s+Item\s+Tier:\s*(\d+)/i);
      if (tierM) unidKpis.push({ lbl: "Drop Tier", val: `Tier ${tierM[1]}`, cls: "amber" });
      dEl.innerHTML = unidKpis.length
        ? unidKpis.map((k, i) => `<div class="kpi-cell${unidKpis.length % 2 === 1 && i === unidKpis.length - 1 ? " span-2" : ""}"><span class="kpi-lbl">${esc(k.lbl)}</span><span class="kpi-val ${k.cls}">${esc(k.val)}</span></div>`).join("")
        : `<div class="kpi-cell span-2 is-msg"><span class="kpi-lbl">Identify in-game with Scroll of Wisdom or Hooded One for exact PoB2 deltas.</span></div>`;
      configureEquipAction("", false, false, "");
      syncHeight();
      return;
    }

    if (!rawDelta) {
      const parsed = parsedItem;
      vEl.textContent = parsed ? `${parsed.rarity} ${parsed.itemType}` : "Item Inspected";
      vEl.classList.remove("is-blocked", "is-unid");
      vEl.style.color = "#e0c793";
      setTextWithTitle(sEl, "");
      if (cmp && cmp.error) {
        wEl.className = "warn-banner";
        wEl.style.display = "block";
        wEl.innerHTML = `${SVG_WARN} ${esc(cmp.error)}`;
      } else {
        wEl.style.display = "none";
      }
      fEl.style.display = "none";
      dEl.innerHTML = "";
      configureEquipAction("", false, false, "");
      syncHeight();
      return;
    }

    const isSelfEquipped = CS.isSelfEquippedSlot(cmp, rawDelta.slotName);
    const fc = resolveFairCompareForSlot(cmp, rawDelta.slotName);
    const usingFair = Boolean(fc && useFairView && fc.delta);
    const delta = usingFair ? fc.delta : rawDelta;

    const verdictUp = String(delta.verdict || "").toUpperCase();
    if (verdictUp === "UNIDENTIFIED") {
      card.className = "pop-card rarity-caution";
      vEl.textContent = "UNIDENTIFIED";
      vEl.classList.remove("is-blocked");
      vEl.classList.add("is-unid");
      vEl.style.color = "#e6b973";
      setTextWithTitle(sEl, rawDelta.slotName ? `→ ${rawDelta.slotName}` : "");
      wEl.className = "warn-banner caution";
      wEl.style.display = "block";
      wEl.innerHTML = `<div>${SVG_WARN} UNIDENTIFIED — Identify in-game before comparing</div>`;
      fEl.style.display = "none";
      fEl.innerHTML = "";
      dEl.innerHTML = `<div class="kpi-cell span-2 is-msg"><span class="kpi-lbl">Identify in-game with Scroll of Wisdom or Hooded One for exact PoB2 deltas.</span></div>`;
      configureEquipAction("", false, false, "");
      syncHeight();
      return;
    }

    const rv = CS.resolveCompareVerdict(rawDelta, delta, {
      isSelfEquipped,
      usingFair,
      fc,
      palette: "popup"
    });
    const isBlockedView = rv.isBlockedView;
    const equipBlocked = rv.equipBlocked;
    const isBuffItem = rv.isBuffItem;
    const warningsList = CS.buildDeltaWarnings(delta, rawDelta);

    configureEquipAction(rawDelta.slotName || "", rv.isTrueNonBlockedUpgrade, equipBlocked, warningsList.join(" · "), isSelfEquipped);

    vEl.textContent = rv.label;
    vEl.classList.toggle("is-blocked", !isSelfEquipped && isBlockedView);
    vEl.classList.remove("is-unid");
    vEl.style.color = rv.color;
    setTextWithTitle(
      sEl,
      isSelfEquipped
        ? `(${rawDelta.slotName})`
        : `→ ${delta.slotName}${delta.equippedName && delta.equippedName !== "(Empty)" ? ` vs ${delta.equippedName}` : " (Empty)"}`
    );

    const allBannerLines = warningsList.slice(0, 4).map(w => `<div>${SVG_WARN} ${esc(w)}</div>`);
    const unlockSteps = (!isSelfEquipped && currentData && Array.isArray(currentData.unlockSteps)) ? currentData.unlockSteps : [];
    if (unlockSteps.length && (equipBlocked || delta.breaksResistCap)) {
      const topStep = unlockSteps[0];
      if (topStep && topStep.enablerSlot && topStep.label) {
        allBannerLines.push(`<div style="color:#e6c27a;">${SVG_STAR} 2-Step Unlock: Shop <b>${esc(topStep.enablerSlot)}</b> (${esc(topStep.label)}) — open Gear &amp; Trade to cart both</div>`);
      }
    }
    const unparsedNotice = CS.buildUnparsedModsNotice(delta, parsedItem);
    if (unparsedNotice) {
      allBannerLines.push(`<div>${SVG_WARN} ${esc(unparsedNotice)}</div>`);
    }
    if (allBannerLines.length) {
      wEl.className = (warningsList.length > 0 || equipBlocked) ? "warn-banner" : "warn-banner caution";
      wEl.style.display = "block";
      wEl.innerHTML = allBannerLines.join("");
    } else {
      wEl.style.display = "none";
      wEl.innerHTML = "";
    }

    // Fair Potential Banner (supports copiedAnoint + Catalyst + Quality + exact Apples-to-Apples Runes!)
    if (fc && !isBuffItem) {
      const potLabel = CS.formatFairSummary(fc, { compactQuality: true, fallback: "Upgraded" });
      const tipParts = [];
      if (Array.isArray(fc.addedRunes) && fc.addedRunes.length) {
        tipParts.push((fc.replacedPreSocketed ? "Re-socket: " : "") + fc.addedRunes.join(" + "));
      }
      if (fc.copiedAnoint) tipParts.push(`Copied Anoint: ${fc.copiedAnoint}`);
      if (fc.copiedCatalyst && fc.simulatedCatalystQuality > 0) {
        tipParts.push(`+${fc.simulatedCatalystQuality}% ${fc.copiedCatalyst} Catalyst`);
      }
      const fairBossBit = (fc.delta && fc.delta.bossDpsPct != null && Math.abs(fc.delta.bossDpsPct) >= 0.05)
        ? ` · ${fmtPct(fc.delta.bossDpsPct)} Boss`
        : "";
      const rawBossBit = (rawDelta && rawDelta.bossDpsPct != null && Math.abs(rawDelta.bossDpsPct) >= 0.05)
        ? ` · ${fmtPct(rawDelta.bossDpsPct)} Boss`
        : "";
      const rawLineHtml = (!isSelfEquipped && useFairView)
        ? `<span style="display:block;font-size:8.8px;color:var(--muted);margin-top:1px;">Raw: ${esc(fmtPct(rawDelta.clearDpsPct))} DPS${esc(rawBossBit)} · ${esc(fmtPct(rawDelta.ehpPct))} eHP</span>`
        : "";
      const bannerTitle = isSelfEquipped
        ? `Rune Tip (${potLabel})${tipParts.length ? `: ${tipParts.join(" · ")}` : ""}`
        : `Fair Potential (${potLabel})${tipParts.length ? `: ${tipParts.join(" · ")}` : ""}${useFairView ? ` | Raw: ${fmtPct(rawDelta.clearDpsPct)} DPS${rawBossBit} · ${fmtPct(rawDelta.ehpPct)} eHP` : ""}`;
      const bannerLabel = isSelfEquipped
        ? `Rune Tip (w/ ${esc(potLabel)})`
        : (useFairView ? `Potential (${esc(potLabel)})` : `w/ ${esc(potLabel)}`);
      const toggleLabel = isSelfEquipped
        ? (useFairView ? "Current" : "Preview")
        : (useFairView ? "Raw" : "Potential");
      fEl.style.display = "flex";
      fEl.innerHTML = `
        <span style="min-width:0;line-height:1.25;" title="${esc(bannerTitle)}">
          <span><b>${bannerLabel}:</b> ${esc(fmtPct(fc.delta.clearDpsPct))} DPS${esc(fairBossBit)} · ${esc(fmtPct(fc.delta.ehpPct))} eHP</span>
          ${rawLineHtml}
        </span>
        <button id="popFairToggle" type="button" class="fair-btn ${useFairView ? "active" : ""}">${esc(toggleLabel)}</button>
      `;
      const ft = document.getElementById("popFairToggle");
      if (ft) ft.onclick = () => { useFairView = !useFairView; renderSlotDelta(rawDelta); };
    } else {
      fEl.style.display = "none";
      fEl.innerHTML = "";
    }

    // Crisp 2-Column Tabular KPI Grid (semantic colors strictly on numeric values)
    const kpis = [];
    const baseMetrics = (cmp && cmp.baseMetrics) || null;
    const isHighManaBuild = Boolean(baseMetrics && (fin(baseMetrics.mana, 0) >= 600 || (fin(baseMetrics.mana, 0) > fin(baseMetrics.life, 0) * 0.6)));
    const isShieldSlot = /shield|buckler|targe/i.test((parsedItem && parsedItem.itemType) || "") || /Weapon 2/i.test(delta.slotName || "");
    const isBootsSlot = /boots/i.test(delta.slotName || "");

    if (Math.abs(delta.clearDpsPct || 0) >= 0.05) {
      kpis.push({ lbl: "Clear DPS", val: fmtPct(delta.clearDpsPct), cls: delta.clearDpsPct > 0 ? "pos" : "neg" });
    }
    if (delta.bossDpsPct != null && Math.abs(delta.bossDpsPct) >= 0.05) {
      kpis.push({ lbl: "Boss DPS", val: fmtPct(delta.bossDpsPct), cls: delta.bossDpsPct > 0 ? "pos" : "neg" });
    }
    if (Math.abs(delta.ehpPct || 0) >= 0.05) {
      kpis.push({ lbl: "Total eHP", val: fmtPct(delta.ehpPct), cls: delta.ehpPct > 0 ? "pos" : "neg" });
    }
    if (Math.abs(delta.worstMaxHitDelta || 0) >= 1) {
      kpis.push({ lbl: `${delta.newWorstMaxHitType || "Worst"} Max Hit`, val: fmtInt(delta.worstMaxHitDelta), cls: delta.worstMaxHitDelta > 0 ? "pos" : "neg" });
    }
    if (delta.fireResDelta) kpis.push({ lbl: "Fire Res", val: `${fmtInt(delta.fireResDelta)}%`, cls: delta.fireResDelta > 0 ? "pos" : "neg" });
    if (delta.coldResDelta) kpis.push({ lbl: "Cold Res", val: `${fmtInt(delta.coldResDelta)}%`, cls: delta.coldResDelta > 0 ? "pos" : "neg" });
    if (delta.lightResDelta) kpis.push({ lbl: "Light Res", val: `${fmtInt(delta.lightResDelta)}%`, cls: delta.lightResDelta > 0 ? "pos" : "neg" });
    if (delta.chaosResDelta) kpis.push({ lbl: "Chaos Res", val: `${fmtInt(delta.chaosResDelta)}%`, cls: delta.chaosResDelta > 0 ? "pos" : "neg" });
    if (delta.spiritDelta) kpis.push({ lbl: "Spirit", val: fmtInt(delta.spiritDelta), cls: delta.spiritDelta > 0 ? "pos" : "neg" });
    if (delta.spiritUnreservedDelta && delta.spiritUnreservedDelta !== delta.spiritDelta) {
      kpis.push({ lbl: "Free Spirit", val: fmtInt(delta.spiritUnreservedDelta), cls: delta.spiritUnreservedDelta > 0 ? "pos" : "neg" });
    }
    if (delta.blockChanceDelta && Math.abs(delta.blockChanceDelta) >= 0.5 && (isShieldSlot || Math.abs(delta.blockChanceDelta) >= 1)) {
      kpis.push({ lbl: "Block", val: `${fmtInt(delta.blockChanceDelta)}%`, cls: delta.blockChanceDelta > 0 ? "pos" : "neg" });
    }
    if (Math.abs(delta.moveSpeedDeltaPct || 0) >= 0.5 || (isBootsSlot && Math.abs(delta.moveSpeedDeltaPct || 0) >= 0.1)) {
      kpis.push({ lbl: "Move Speed", val: `${fmtInt(delta.moveSpeedDeltaPct)}%`, cls: delta.moveSpeedDeltaPct > 0 ? "pos" : "neg" });
    }
    if (delta.manaDelta && Math.abs(delta.manaDelta) >= (isHighManaBuild ? 10 : 25)) {
      kpis.push({ lbl: "Mana", val: fmtInt(delta.manaDelta), cls: delta.manaDelta > 0 ? "pos" : "neg" });
    }
    if (delta.manaSustainNetDelta && Math.abs(delta.manaSustainNetDelta) >= 1.5) {
      kpis.push({ lbl: "Mana Sustain", val: `${delta.manaSustainNetDelta >= 0 ? "+" : ""}${Number(delta.manaSustainNetDelta).toFixed(1)}/s`, cls: delta.manaSustainNetDelta > 0 ? "pos" : "neg" });
    }
    if (delta.lifeDelta) kpis.push({ lbl: "Life", val: fmtInt(delta.lifeDelta), cls: delta.lifeDelta > 0 ? "pos" : "neg" });
    if (delta.esDelta) kpis.push({ lbl: "Energy Shield", val: fmtInt(delta.esDelta), cls: delta.esDelta > 0 ? "pos" : "neg" });
    if (delta.armourDelta && Math.abs(delta.armourDelta) >= 25) {
      kpis.push({ lbl: "Armour", val: fmtInt(delta.armourDelta), cls: delta.armourDelta > 0 ? "pos" : "neg" });
    }
    if (delta.evasionDelta && Math.abs(delta.evasionDelta) >= 25) {
      kpis.push({ lbl: "Evasion", val: fmtInt(delta.evasionDelta), cls: delta.evasionDelta > 0 ? "pos" : "neg" });
    }
    if (delta.deflectChanceDelta && Math.abs(delta.deflectChanceDelta) >= 0.5) {
      kpis.push({ lbl: "Deflect", val: `${fmtInt(delta.deflectChanceDelta)}%`, cls: delta.deflectChanceDelta > 0 ? "pos" : "neg" });
    }
    if (delta.hasAttrBlocker || rawDelta.hasAttrBlocker) {
      if (delta.strDelta) kpis.push({ lbl: "Strength", val: fmtInt(delta.strDelta), cls: delta.strDelta > 0 ? "pos" : "neg" });
      if (delta.dexDelta) kpis.push({ lbl: "Dexterity", val: fmtInt(delta.dexDelta), cls: delta.dexDelta > 0 ? "pos" : "neg" });
      if (delta.intDelta) kpis.push({ lbl: "Intelligence", val: fmtInt(delta.intDelta), cls: delta.intDelta > 0 ? "pos" : "neg" });
    }

    if (!kpis.length) {
      dEl.innerHTML = isSelfEquipped && !useFairView
        ? `<div class="kpi-cell span-2"><span class="kpi-lbl">Status</span><span class="kpi-val brass">Currently Equipped (${esc(rawDelta.slotName)})</span></div>`
        : (isBuffItem
          ? `<div class="kpi-cell span-2"><span class="kpi-lbl">Activation</span><span class="kpi-val steel">Active on Use (Flask / Charm)</span></div>`
          : `<div class="kpi-cell span-2"><span class="kpi-lbl">Comparison</span><span class="kpi-val neu">0.0% Exact Delta</span></div>`);
    } else {
      const shown = kpis.slice(0, 10);
      dEl.innerHTML = shown.map((k, i) => {
        const spanLast = (shown.length % 2 === 1 && i === shown.length - 1) ? " span-2" : "";
        return `<div class="kpi-cell${spanLast}"><span class="kpi-lbl">${esc(k.lbl)}</span><span class="kpi-val ${k.cls}">${esc(k.val)}</span></div>`;
      }).join("");
    }

    if (openDrawer === "craft") {
      ensureCraftAnalysisLoaded(lastSeq, rawDelta.slotName || "");
    }
    syncHeight();
  }

  // ---- Exact-Stat Trade Filter Rendering (Shared SSOT) ----
  const defaultBoundForMod = (m) => CS.defaultBoundForMod(m, rangeMode);
  const hasNumericBound = (m) => CS.hasNumericBound(m);
  const resolveEqFilterMin = (ed) => CS.resolveEqFilterMin(ed, rangeMode);

  function renderMatchedMods(preserveChecks = false) {
    const tb = document.getElementById("popModsToolbar");
    const eqEl = document.getElementById("popEqFilters");
    const modsEl = document.getElementById("popMods");
    const mods = (currentData && currentData.matchedMods) || [];
    const pseudos = (currentData && currentData.pseudoMods) || [];
    const eqDefs = (currentData && currentData.equipmentDefaults) || [];
    const parsed = currentData && currentData.compare && currentData.compare.parsedItem;
    const rarUp = parsed ? String(parsed.rarity || "").toUpperCase() : "";
    const isUnique = rarUp === "UNIQUE" || rarUp === "RELIC";

    if (!mods.length && !pseudos.length && !eqDefs.length) {
      filterCountLabel = 0;
      const showBasicPriceTab = Boolean(parsed && !parsed.unidentified && !/^Unidentified$/im.test(currentRaw || ""));
      priceTabEl.style.display = showBasicPriceTab ? "inline-flex" : "none";
      if (!showBasicPriceTab) filterPanelEl.classList.remove("open");
      tb.style.display = "none";
      eqEl.style.display = "none";
      eqEl.innerHTML = "";
      modsEl.style.display = "none";
      modsEl.innerHTML = "";
      updateTabLabels();
      syncHeight();
      return;
    }

    const prevChecked = new Map();
    const prevPseudo = new Map();
    const prevEq = new Map();
    if (preserveChecks) {
      modsEl.querySelectorAll(".pop-chk").forEach(cb => prevChecked.set(Number(cb.dataset.idx), cb.checked));
      modsEl.querySelectorAll(".pop-pseudo-chk").forEach(cb => prevPseudo.set(Number(cb.dataset.pidx), cb.checked));
      eqEl.querySelectorAll(".pop-eq-chk").forEach(cb => prevEq.set(cb.dataset.eqkey, cb.checked));
    }

    tb.style.display = "flex";
    document.getElementById("popBaseToggle").parentElement.style.display = isUnique ? "none" : "inline-flex";

    let checkedTotal = 0;
    if (eqDefs.length) {
      eqEl.style.display = "flex";
      eqEl.innerHTML = eqDefs.map((ed, idx) => {
        const chk = (preserveChecks && prevEq.has(ed.key)) ? prevEq.get(ed.key) : !!ed.defaultChecked;
        if (chk) checkedTotal++;
        const bv = resolveEqFilterMin(ed);
        return `<label class="eq-pill ${chk ? "checked" : ""}">
          <input type="checkbox" class="pop-eq-chk" data-eqkey="${esc(ed.key)}" data-eqidx="${idx}" ${chk ? "checked" : ""} />
          <span>${esc(ed.label)}</span>
          ${bv != null ? `<span class="eq-val">≥${bv}</span>` : ""}
        </label>`;
      }).join("");
      eqEl.querySelectorAll(".pop-eq-chk").forEach(cb => {
        cb.onchange = () => {
          if (cb.parentElement) cb.parentElement.classList.toggle("checked", cb.checked);
          updateFilterPillCount();
          clearLivePriceResults();
        };
      });
    } else {
      eqEl.style.display = "none";
      eqEl.innerHTML = "";
    }

    const pseudoHtml = pseudos.map((pm, idx) => {
      const mkey = `p:${idx}`;
      const defB = defaultBoundForMod(pm);
      const val = modCustomBounds.has(mkey) ? modCustomBounds.get(mkey) : defB.val;
      const checked = (preserveChecks && prevPseudo.has(idx)) ? prevPseudo.get(idx) : (isUnique ? false : !!pm.defaultChecked);
      if (checked) checkedTotal++;
      const inpHtml = hasNumericBound(pm)
        ? `<span class="mod-min-wrap"><span class="mod-min-sign">${defB.sign}</span><input type="number" step="any" class="mod-min-inp" data-mkey="${mkey}" data-kind="pseudo" data-midx="${idx}" value="${esc(val)}" placeholder="Any" aria-label="Pseudo stat bound" /></span>`
        : "";
      return `<div class="mod-row pseudo">
        <label class="mod-lbl">
          <input type="checkbox" class="pop-pseudo-chk" data-pidx="${idx}" ${checked ? "checked" : ""} />
          <span class="mcat pse">PSE</span>
          <span class="mod-txt" title="${esc(pm.rawLine)}">${esc(pm.rawLine)}</span>
        </label>
        ${inpHtml}
      </div>`;
    }).join("");

    const modsHtml = mods.map((m, idx) => {
      const mkey = `m:${idx}`;
      const cat = String(m.category || "explicit").toLowerCase();
      const isMut = cat === "mutated" || Boolean(m.mutated);
      const isDes = cat === "desecrated" || Boolean(m.desecrated);
      const catCls = isMut ? "mut" : (isDes ? "des" : (cat === "implicit" ? "imp" : (cat === "fractured" ? "frac" : (cat === "rune" ? "rune" : ""))));
      const catLbl = isMut ? "MUT" : (isDes ? "DES" : (cat === "implicit" ? "IMP" : (cat === "fractured" ? "FRAC" : (cat === "rune" ? "RUNE" : (cat === "enchant" ? "ENC" : "EXP")))));
      const defB = defaultBoundForMod(m);
      const val = modCustomBounds.has(mkey) ? modCustomBounds.get(mkey) : defB.val;
      const checked = (preserveChecks && prevChecked.has(idx)) ? prevChecked.get(idx) : (isUnique ? false : !!m.defaultChecked);
      if (checked) checkedTotal++;
      const inpHtml = hasNumericBound(m)
        ? `<span class="mod-min-wrap"><span class="mod-min-sign">${defB.sign}</span><input type="number" step="any" class="mod-min-inp" data-mkey="${mkey}" data-kind="mod" data-midx="${idx}" value="${esc(val)}" placeholder="Any" aria-label="Mod bound" /></span>`
        : "";
      return `<div class="mod-row">
        <label class="mod-lbl">
          <input type="checkbox" class="pop-chk" data-idx="${idx}" ${checked ? "checked" : ""} />
          <span class="mcat ${catCls}">${catLbl}</span>
          <span class="mod-txt" title="${esc(m.rawLine)}">${esc(m.rawLine)}</span>
        </label>
        ${inpHtml}
      </div>`;
    }).join("");

    modsEl.style.display = (pseudoHtml || modsHtml) ? "flex" : "none";
    modsEl.innerHTML = pseudoHtml + modsHtml;
    modsEl.querySelectorAll(".pop-chk, .pop-pseudo-chk").forEach(cb => {
      cb.onchange = () => {
        updateFilterPillCount();
        clearLivePriceResults();
      };
    });
    modsEl.querySelectorAll(".mod-min-inp").forEach(inp => {
      inp.oninput = () => {
        const mkey = inp.dataset.mkey;
        const valStr = String(inp.value || "").trim();
        modCustomBounds.set(mkey, valStr);
        // Auto-check the mod when user types a specific custom threshold
        if (valStr !== "") {
          const row = inp.closest(".mod-row");
          const cb = row && row.querySelector("input[type='checkbox']");
          if (cb && !cb.checked) {
            cb.checked = true;
            updateFilterPillCount();
          }
        }
        clearLivePriceResults();
      };
    });

    filterCountLabel = checkedTotal;
    priceTabEl.style.display = "inline-flex";
    updateTabLabels();
    syncHeight();
  }

  function updateFilterPillCount() {
    filterCountLabel = document.querySelectorAll(".pop-chk:checked, .pop-pseudo-chk:checked, .pop-eq-chk:checked").length;
    updateTabLabels();
  }

  function readModBound(m, mkey) {
    const inp = document.querySelector(`.mod-min-inp[data-mkey="${mkey}"]`);
    let rawVal = inp ? String(inp.value || "").trim() : (modCustomBounds.has(mkey) ? modCustomBounds.get(mkey) : defaultBoundForMod(m).val);
    if (rawVal === "") return { min: null, max: null };
    const n = Number(rawVal);
    if (!Number.isFinite(n)) return { min: null, max: null };
    return m.boundIsMax ? { min: null, max: n } : { min: n, max: null };
  }

  function buildTradePayload() {
    const parsed = currentData && currentData.compare && currentData.compare.parsedItem;
    const mods = (currentData && currentData.matchedMods) || [];
    const pseudos = (currentData && currentData.pseudoMods) || [];
    const eqDefs = (currentData && currentData.equipmentDefaults) || [];
    const selectedMods = [];
    document.querySelectorAll(".pop-pseudo-chk:checked").forEach(cb => {
      const idx = Number(cb.dataset.pidx);
      const pm = pseudos[idx];
      if (!pm) return;
      const b = readModBound(pm, `p:${idx}`);
      selectedMods.push({ statId: pm.statId, min: b.min, max: b.max });
    });
    document.querySelectorAll(".pop-chk:checked").forEach(cb => {
      const idx = Number(cb.dataset.idx);
      const m = mods[idx];
      if (!m) return;
      const b = readModBound(m, `m:${idx}`);
      selectedMods.push({ statId: m.statId, min: b.min, max: b.max });
    });
    const equipmentFilters = {};
    let eqAny = false;
    document.querySelectorAll(".pop-eq-chk:checked").forEach(cb => {
      const ed = eqDefs[Number(cb.dataset.eqidx)];
      if (!ed) return;
      // Never wipe checked equipment filters when rangeMode === "any"!
      const mn = resolveEqFilterMin(ed);
      if (mn != null) {
        equipmentFilters[ed.key] = { min: mn };
        eqAny = true;
      }
    });
    const includeBaseType = !!document.getElementById("popBaseToggle").checked;
    return {
      parsedItem: parsed,
      rawText: currentRaw || null,
      selectedMods,
      equipmentFilters: eqAny ? equipmentFilters : null,
      includeBaseType,
      league: currentData ? currentData.league : null,
      statusMode: pfStatusMode,
      corrupted: pfCorrupted,
      sanctified: pfSanctified,
      ilvlMin: pfIlvlMin,
      anyExplicit: pfAnyExplicit
    };
  }

  document.querySelectorAll("[data-rmode]").forEach(btn => {
    btn.onclick = () => {
      rangeMode = btn.dataset.rmode;
      modCustomBounds.clear();
      document.querySelectorAll("[data-rmode]").forEach(b => b.classList.toggle("active", b.dataset.rmode === rangeMode));
      clearLivePriceResults();
      renderMatchedMods(true);
    };
  });
  document.getElementById("popBaseToggle").onchange = () => clearLivePriceResults();

  // ---- Action Handlers (Equip, Undo, Sync Gem, Live Price Check, Open Trade 2) ----
  async function handleEquipClick(triggerBtn) {
    if (!currentRaw || !activeEquipSlot || actionState.mode === "equip_blocked" || actionState.mode === "trade") return;
    const mySeq = lastSeq;
    const slot = activeEquipSlot;
    const wEl = document.getElementById("popWarnings");
    clearEquipUndoTimers();
    triggerBtn.disabled = true;
    triggerBtn.textContent = `EQUIPPING → ${slot}…`;

    try {
      const r = await apiCall("/api/gear/equip", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ raw: currentRaw, slot })
      });
      if (mySeq !== lastSeq) return;
      if (r && r.ok) {
        const prevRaw = (r.prevRaw != null) ? String(r.prevRaw) : (r.previousRaw != null ? String(r.previousRaw) : "");
        const resolvedSlot = r.slot || slot;
        equipUndoState = { slot: resolvedSlot, requestedSlot: slot, prevRaw };
        equippedSlotsThisItem.add(resolvedSlot);
        if (slot) equippedSlotsThisItem.add(slot);
        actionState.equippedSlot = resolvedSlot;
        renderActionButtons();

        let secsLeft = 5;
        undoEquipBtn.style.display = "inline-flex";
        undoEquipBtn.disabled = false;
        undoEquipBtn.textContent = `Undo (${secsLeft}s)`;
        equipUndoInterval = setInterval(() => {
          secsLeft--;
          if (secsLeft > 0) {
            undoEquipBtn.textContent = `Undo (${secsLeft}s)`;
          } else {
            clearInterval(equipUndoInterval);
            equipUndoInterval = null;
          }
        }, 1000);
        equipUndoTimer = setTimeout(() => {
          if (mySeq !== lastSeq) return;
          clearEquipUndoTimers();
          undoEquipBtn.style.display = "none";
          syncHeight();
        }, 5000);
        syncHeight();
      } else {
        wEl.className = "warn-banner";
        wEl.style.display = "block";
        wEl.innerHTML = `${SVG_WARN} ${esc((r && r.error) || "Could not equip item to slot")}`;
        actionState.equippedSlot = "";
        renderActionButtons();
        syncHeight();
      }
    } catch (_) {
      if (mySeq !== lastSeq) return;
      wEl.className = "warn-banner";
      wEl.style.display = "block";
      wEl.innerHTML = `${SVG_WARN} Equip endpoint unavailable — update backend or use F6 Scan`;
      actionState.equippedSlot = "";
      renderActionButtons();
      syncHeight();
    }
  }

  undoEquipBtn.onclick = async () => {
    if (!equipUndoState) return;
    const mySeq = lastSeq;
    const { slot, requestedSlot, prevRaw } = equipUndoState;
    pauseEquipUndoTimers();
    undoEquipBtn.disabled = true;
    undoEquipBtn.textContent = "Restoring…";

    try {
      const r = await apiCall("/api/gear/equip", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ raw: prevRaw, slot, undo: true })
      });
      if (mySeq !== lastSeq) return;
      if (r && r.ok) {
        clearEquipUndoTimers();
        equippedSlotsThisItem.delete(slot);
        if (requestedSlot) equippedSlotsThisItem.delete(requestedSlot);
        undoEquipBtn.style.display = "none";
        actionState.equippedSlot = "";
        renderActionButtons();
      } else {
        undoEquipBtn.disabled = false;
        undoEquipBtn.textContent = "Retry Undo";
      }
    } catch (_) {
      if (mySeq !== lastSeq) return;
      undoEquipBtn.disabled = false;
      undoEquipBtn.textContent = "Retry Undo";
    }
    syncHeight();
  };

  async function loadSupportTargetGroups(seq) {
    const wrap = document.getElementById("popSkillTargets");
    const pillsEl = document.getElementById("popSkillPills");
    supportTargetGroups = [];
    selectedSupportTarget = null;

    let skillsArr = [];
    let lastScannedIdx = null;
    try {
      const sk = await apiCall("/api/calc/skills");
      if (sk && Array.isArray(sk.skills) && sk.skills.length) {
        skillsArr = sk.skills;
        if (typeof sk.lastScannedGroup === "number") lastScannedIdx = sk.lastScannedGroup;
      }
    } catch (_) {}

    if (!skillsArr.length) {
      try {
        const st = await apiCall("/api/state");
        const fromSt = (st && Array.isArray(st.customSkills) && st.customSkills.length)
          ? st.customSkills
          : (st && st.pobCalc && Array.isArray(st.pobCalc.skills) ? st.pobCalc.skills : []);
        if (fromSt.length) skillsArr = fromSt;
      } catch (_) {}
    }

    if (seq !== lastSeq) return;

    const groups = [];
    skillsArr.forEach((g, idx) => {
      if (!g || g.enabled === false) return;
      const gName = (g.label || (Array.isArray(g.gems) && g.gems[0] && g.gems[0].name) || "").trim();
      if (!gName || /^(Crossbow Shot|Basic Bolt|Bow Shot|Mace Strike|Quarterstaff Strike|Spear Stab|Dagger Stab|Sword Slash|Axe Slash|Axe Strike|Claw Slash|Claw Strike|Flail Strike|Staff Strike|Unarmed Strike|Default Attack)$/i.test(gName)) return;
      groups.push({ index: idx, name: gName });
    });

    supportTargetGroups = groups;
    wrap.classList.add("show");
    if (!groups.length) {
      pillsEl.innerHTML = `<span style="font-size:9px;color:var(--muted);">No active skill groups yet — scan an Active Skill Gem first.</span>`;
      syncHeight();
      return;
    }

    const defaultGrp = (lastScannedIdx != null && groups.find(g => g.index === lastScannedIdx)) || groups[0];
    selectedSupportTarget = defaultGrp;

    const renderPills = () => {
      pillsEl.innerHTML = groups.map((g, i) => {
        const active = selectedSupportTarget && selectedSupportTarget.index === g.index;
        return `<button type="button" class="skill-pill ${active ? "active" : ""}" data-sgidx="${i}">→ ${esc(g.name)}</button>`;
      }).join("");
      pillsEl.querySelectorAll("[data-sgidx]").forEach(btn => {
        btn.onclick = () => {
          const picked = groups[Number(btn.dataset.sgidx)];
          if (!picked) return;
          selectedSupportTarget = picked;
          renderPills();
        };
      });
    };
    renderPills();
    syncHeight();
  }

  async function handleSyncGemClick(btn) {
    if (!currentRaw) return;
    const mySeq = lastSeq;
    btn.disabled = true;
    btn.textContent = "SYNCING…";
    try {
      const payload = { parseGemRaw: currentRaw };
      if (selectedSupportTarget) {
        payload.targetGroup = selectedSupportTarget.name;
        payload.groupIndex = selectedSupportTarget.index;
      }
      const r = await apiCall("/api/calc/skills", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(payload)
      });
      if (mySeq !== lastSeq) return;
      if (r && r.ok) {
        const dps = r.sheet && r.sheet.metrics ? `${Math.round(r.sheet.metrics.combinedDps)} DPS` : "";
        const tgt = selectedSupportTarget ? ` → ${selectedSupportTarget.name}` : "";
        btn.className = "pop-btn equipped";
        btn.innerHTML = `${SVG_CHECK} ${esc(dps ? `SYNCED${tgt} (${dps})` : `SYNCED${tgt}`)}`;
        clearTimeout(gemDismissTimer);
        gemDismissTimer = setTimeout(() => { if (mySeq === lastSeq) dismiss(); }, 950);
      } else {
        const wEl = document.getElementById("popWarnings");
        wEl.className = "warn-banner";
        wEl.style.display = "block";
        wEl.innerHTML = `${SVG_WARN} ${esc((r && r.error) || "Could not sync gem")}`;
        renderActionButtons();
        syncHeight();
      }
    } catch (_) {
      if (mySeq !== lastSeq) return;
      renderActionButtons();
    }
  }

  async function runLivePriceCheck() {
    if (!currentData || !currentData.compare || !currentData.compare.parsedItem) return;
    const myItemSeq = lastSeq;
    const myLSeq = ++listingsSeq;
    listingsBtn.disabled = true;
    listingsBtn.textContent = "CHECKING…";
    valCardEl.classList.add("show");
    valCardEl.innerHTML = `<div style="display:flex;flex-direction:column;gap:4px;" aria-busy="true">
      <div style="font-size:9.4px;color:var(--text-2);text-align:center;">Querying live PoE 2 Trade 2 market…</div>
      <div class="omen-skeleton pop-skel-row"></div>
    </div>`;
    listingsEl.classList.remove("show");
    listingsEl.innerHTML = "";
    syncHeight();

    const payload = buildTradePayload();
    try {
      let r = null;
      try {
        r = await apiCall("/api/trade2/live-price-check", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify(payload)
        });
      } catch (primaryErr) {
        // Fallback smoothly to legacy endpoint if backend route is unavailable
        r = await apiCall("/api/calc/trade-listings", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify(payload)
        });
      }
      if (myItemSeq !== lastSeq || myLSeq !== listingsSeq) return;
      if (!r || !r.ok) {
        const rateTxt = (r && r.rateLimited && r.retryAfterSec) ? ` (retry in ${r.retryAfterSec}s)` : "";
        valCardEl.innerHTML = `<div style="font-size:9.6px;color:var(--crimson-text);">${SVG_WARN} ${esc(((r && r.error) || "Trade 2 live check unavailable") + rateTxt)}</div>`;
      } else if (!r.listings || !r.listings.length) {
        valCardEl.innerHTML = `<div style="display:flex;align-items:center;justify-content:space-between;gap:6px;font-size:9.6px;">
          <span style="color:var(--text-2);">${r.error ? esc(r.error) : `0 matches (${r.total || 0} total) — relax a filter or switch to All Online`}</span>
          ${r.tradeUrl ? `<button type="button" class="link-btn" id="emptyOpenSearchBtn"><span>Trade 2</span>${SVG_EXT}</button>` : ""}
        </div>`;
        const ob = document.getElementById("emptyOpenSearchBtn");
        if (ob && r.tradeUrl) ob.onclick = () => openTradeUrl(r.tradeUrl);
      } else {
        renderLiveValuationAndListings(r);
      }
    } catch (e) {
      if (myItemSeq !== lastSeq || myLSeq !== listingsSeq) return;
      valCardEl.innerHTML = `<div style="font-size:9.6px;color:var(--crimson-text);">${SVG_WARN} ${esc(String(e || "Trade 2 lookup failed"))}</div>`;
    } finally {
      if (myItemSeq === lastSeq && myLSeq === listingsSeq) {
        listingsBtn.disabled = false;
        listingsBtn.textContent = "LIVE PRICE CHECK";
        syncHeight();
      }
    }
  }

  listingsBtn.onclick = runLivePriceCheck;
  document.getElementById("drawerLiveCheckBtn").onclick = runLivePriceCheck;

  async function handleOpenTradeClick() {
    if (!currentData) return;
    const parsed = currentData.compare && currentData.compare.parsedItem;
    let url = currentData.defaultTradeUrl || (currentData.price && currentData.price.tradeUrl) || "";

    if (parsed) {
      const payload = buildTradePayload();
      try {
        const r = await apiCall("/api/trade2/price-check-query", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify(payload)
        });
        if (r && r.ok && (r.url || r.tradeUrl)) {
          url = r.url || r.tradeUrl;
        }
      } catch (_) {
        try {
          const r2 = await apiCall("/api/calc/trade-url", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify(payload)
          });
          if (r2 && r2.ok && r2.url) url = r2.url;
        } catch (_) {}
      }
    }
    openTradeUrl(url);
  }

  function dispatchFooterButton(btn) {
    const act = btn.dataset.action || "trade";
    if (act === "equip") handleEquipClick(btn);
    else if (act === "sync_gem") handleSyncGemClick(btn);
    else if (act === "trade") handleOpenTradeClick();
  }
  primaryCtaBtn.onclick = () => dispatchFooterButton(primaryCtaBtn);
  secondaryCtaBtn.onclick = () => dispatchFooterButton(secondaryCtaBtn);

  // ---- Archetype Classifiers (0ms Local) ----
  const parseStackQty = (stackSizeStr) => CS.parseStackQty(stackSizeStr);

  function parseRawHeader(raw) {
    const lines = String(raw || "")
      .split(/\r?\n/)
      .map(l => l.trim())
      .filter(l => l && !/^You cannot use this item\.?\s*(?:Its stats will be ignored\.?)?$/i.test(l));
    const ic = (lines.find(l => /^Item Class:/i.test(l)) || "").replace(/^Item Class:/i, "").trim();
    const rarLine = lines.find(l => /^Rarity:/i.test(l)) || "";
    const rarity = rarLine.replace(/^Rarity:/i, "").trim();
    const rIdx = lines.indexOf(rarLine);
    const name = (rIdx >= 0 && lines[rIdx + 1] && !/^-{3,}$/.test(lines[rIdx + 1])) ? lines[rIdx + 1] : (ic || "");
    const base = (rIdx >= 0 && lines[rIdx + 2] && !/^-{3,}$/.test(lines[rIdx + 2])) ? lines[rIdx + 2] : "";
    const stackM = String(raw || "").match(/^Stack Size:\s*([^\r\n]+)/im);
    const ilvlM = String(raw || "").match(/^Item Level:\s*(\d+)/im);
    const stackSize = stackM ? stackM[1].trim() : "";
    return {
      itemClass: ic,
      rarity,
      name,
      base,
      stackSize,
      stackQty: parseStackQty(stackSize),
      itemLevel: ilvlM ? Number(ilvlM[1]) : 0
    };
  }

  function detectCarvedGem(raw) {
    const lines = String(raw || "").split(/\r?\n/).map(l => l.trim()).filter(Boolean);
    const ic = (lines.find(l => /^Item Class:/i.test(l)) || "").replace(/^Item Class:/i, "").trim();
    const rarLine = lines.find(l => /^Rarity:/i.test(l)) || "";
    const rar = rarLine.replace(/^Rarity:/i, "").trim();
    if (/uncut/i.test(ic)) return null;
    if (!/^gem$/i.test(rar) && !/\b(skill|support|spirit)\s+gems?\b/i.test(ic)) return null;
    const rIdx = lines.indexOf(rarLine);
    const cand = (rIdx >= 0 && lines[rIdx + 1] && !/^-{3,}$/.test(lines[rIdx + 1])) ? lines[rIdx + 1] : ic;
    const name = cand || ic;
    if (/^uncut\b/i.test(name)) return null;
    const beforeReq = String(raw || "").split(/^Requirements:/im)[0] || "";
    const lvM = beforeReq.match(/^Level:\s*(\d+)/im);
    const qM = beforeReq.match(/^Quality:\s*\+?(\d+)%/im);
    const isSupport = /support/i.test(ic);
    return {
      name,
      itemClass: ic || "Skill Gems",
      level: lvM ? Number(lvM[1]) : 0,
      quality: qM ? Number(qM[1]) : 0,
      isSupport
    };
  }

  function detectUncutGem(raw) {
    const hdr = parseRawHeader(raw);
    if (!/uncut/i.test(hdr.itemClass) && !/^uncut\b/i.test(hdr.name)) return null;
    const lvM = String(raw || "").match(/^(?:Level|Item Level):\s*(\d+)/im);
    const tier = lvM ? Number(lvM[1]) : 1;
    const kind = /support/i.test(hdr.itemClass + " " + hdr.name) ? "support" : (/spirit/i.test(hdr.itemClass + " " + hdr.name) ? "spirit" : "skill");
    return {
      name: hdr.name || hdr.itemClass,
      itemClass: hdr.itemClass || "Uncut Gems",
      tier,
      kind,
      stackQty: hdr.stackQty,
      stackSize: hdr.stackSize
    };
  }

  function detectWaystoneOrTablet(raw) {
    const hdr = parseRawHeader(raw);
    const ic = hdr.itemClass;
    const nb = `${hdr.name} ${hdr.base}`;
    const isWaystone = /\bwaystones?\b/i.test(ic) || /^Waystone Tier:\s*\d+/im.test(String(raw || ""));
    const isTablet = /\btablets?\b/i.test(ic) || /\bprecursor\s+tablets?\b/i.test(nb);
    if (!isWaystone && !isTablet) return null;
    const tM = String(raw || "").match(/^Waystone Tier:\s*(\d+)/im);
    return { ...hdr, isWaystone, isTablet, tier: tM ? Number(tM[1]) : 0 };
  }

  function detectBulkOrCurrencyItem(raw) {
    const hdr = parseRawHeader(raw);
    if (!hdr.name) return null;
    const isCurrRar = /^currency$/i.test(hdr.rarity);
    const isBulkClass = /\b(stackable currency|currency|augments?|socketables?|runes?|soul cores?|idols?|incubators?|wombgifts?|omens?|distilled|emotions?|essences?|catalysts?|fragments?|map fragments?|pinnacle|abyssal|ultimatum|inscribed|barya|djinn|expedition|logbooks?|relics?|splinters?|breach|delirium|ritual)\b/i.test(hdr.itemClass);
    if (!isCurrRar && !isBulkClass) return null;
    return hdr;
  }

  function detectCraftableBase(raw) {
    const hdr = parseRawHeader(raw);
    const rarLow = String(hdr.rarity || "").toLowerCase();
    if (rarLow !== "normal") return null;
    const text = String(raw || "");
    if (/^(Corrupted|Twice Corrupted|Sanctified|Mirrored|Unidentified)$/im.test(text)) return null;
    if (/\b(flasks?|charms?|quest|gems?|waystones?|tablets?|currency|fragments?|logbooks?|barya|ultimatum|relics?|maps?)\b/i.test(hdr.itemClass)) {
      return null;
    }
    const isEquippableClass = /\b(bows?|crossbows?|wands?|staff|staves|quarterstaff|quarterstaves|warstaff|warstaves|sceptres?|maces?|swords?|axes?|daggers?|claws?|spears?|flails?|talismans?|traps?|shields?|bucklers?|targes?|focus|foci|quivers?|helmets?|body armours?|gloves?|boots?|amulets?|rings?|belts?|jewels?)\b/i.test(hdr.itemClass);
    if (!isEquippableClass) return null;
    return hdr;
  }

  // ---- Inline 62x18 SVG 7-Day Sparkline & Economy Valuation Helpers ----
  function buildSparklineSvg(points, changePct) {
    if (!Array.isArray(points)) return "";
    const nums = points.map(Number).filter(Number.isFinite);
    if (nums.length < 2) return "";
    const w = 62, h = 18, padX = 2, padY = 2.5;
    const minV = Math.min(...nums);
    const maxV = Math.max(...nums);
    const span = maxV - minV;
    const coords = nums.map((v, i) => {
      const x = padX + (i / (nums.length - 1)) * (w - padX * 2);
      const norm = span > 1e-9 ? (v - minV) / span : 0.5;
      const y = h - padY - norm * (h - padY * 2);
      return [x, y];
    });
    const polyPts = coords.map(([x, y]) => `${x.toFixed(1)},${y.toFixed(1)}`).join(" ");
    const areaPts = `${padX.toFixed(1)},${(h - 1).toFixed(1)} ${polyPts} ${(w - padX).toFixed(1)},${(h - 1).toFixed(1)}`;
    const lastPt = coords[coords.length - 1];
    const ch = fin(changePct, 0);
    const stroke = ch > 1 ? "#48a870" : (ch < -1 ? "#c94a4a" : "#c8a86b");
    return `<svg class="spark-svg" viewBox="0 0 ${w} ${h}" aria-label="7-day price trend">
      <polygon points="${areaPts}" fill="${stroke}" fill-opacity="0.14" />
      <polyline points="${polyPts}" fill="none" stroke="${stroke}" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" />
      <circle cx="${lastPt[0].toFixed(1)}" cy="${lastPt[1].toFixed(1)}" r="1.7" fill="${stroke}" />
    </svg>`;
  }

  function renderEconomyValuationCard(containerEl, pr, itemName, itemClass, stackQty) {
    const qty = Math.max(1, fin(stackQty, 1));
    const found = Boolean(pr && pr.found);
    const unitEx = found ? fin(pr.unitEx ?? pr.exalted, 0) : 0;
    const unitChaos = found ? fin(pr.unitChaos, 0) : 0;
    const unitDiv = found ? fin(pr.unitDiv ?? pr.divine, 0) : 0;
    const stackEx = found ? fin(pr.stackEx, unitEx * qty) : 0;
    const stackDiv = found ? fin(pr.stackDiv, unitDiv * qty) : 0;

    let unitLine = (pr && pr.label) || "Unlisted — Check Trade 2";
    if (found) {
      if (unitDiv >= 1.0) {
        unitLine = `${unitDiv.toFixed(2)} Div · ${fmtUnitEx(unitEx)}`;
      } else if (unitChaos > 0.05) {
        unitLine = `${fmtUnitEx(unitEx)} · ${unitChaos >= 10 ? unitChaos.toFixed(1) : unitChaos.toFixed(2)} C`;
      } else {
        unitLine = fmtUnitEx(unitEx);
      }
    }

    let stackLine = "";
    if (found && qty > 1) {
      const divTail = stackDiv >= 0.05 ? ` · ${stackDiv.toFixed(2)} Div` : "";
      stackLine = `×${qty} = ${fmtUnitEx(stackEx)}${divTail}`;
    }

    const change7d = (pr && pr.change7dPct != null && Number.isFinite(Number(pr.change7dPct)))
      ? Number(pr.change7dPct) : null;
    const sparkSvg = found ? buildSparklineSvg(pr.sparkline7d, change7d) : "";
    let deltaBadge = "";
    if (change7d != null) {
      const dCls = change7d > 0.5 ? "up" : (change7d < -0.5 ? "dn" : "");
      deltaBadge = `<span class="delta-7d ${dCls}">${change7d >= 0 ? "+" : ""}${change7d.toFixed(1)}% 7d</span>`;
    }

    let liqHtml = `<span class="liq-pill">${esc((pr && pr.source) ? pr.source : "Live Market")}</span>`;
    if (pr && pr.volume != null && Number.isFinite(Number(pr.volume))) {
      const vol = Number(pr.volume);
      if (vol >= 50) liqHtml = `<span class="liq-pill high" title="Trade volume: ${vol}">High Liquidity</span>`;
      else if (vol >= 10) liqHtml = `<span class="liq-pill med" title="Trade volume: ${vol}">Med Liquidity</span>`;
      else liqHtml = `<span class="liq-pill low" title="Trade volume: ${vol}">Low Liquidity</span>`;
    }

    containerEl.innerHTML = `
      <div class="econ-card">
        <div class="econ-main">
          <div class="econ-prices">
            <div class="econ-unit">${esc(unitLine)}</div>
            ${stackLine ? `<div class="econ-stack">${esc(stackLine)}</div>` : ""}
          </div>
          <div class="econ-spark-wrap">
            ${sparkSvg}
            ${deltaBadge}
          </div>
        </div>
        <div class="econ-sub">
          ${liqHtml}
          <button id="popLogDropBtn" type="button" class="log-drop-btn" title="Log to Session Map ROI Ledger">+ Log Drop</button>
        </div>
      </div>
    `;

    const logBtn = document.getElementById("popLogDropBtn");
    if (logBtn) {
      logBtn.onclick = async () => {
        if (logBtn.disabled) return;
        const mySeq = lastSeq;
        logBtn.disabled = true;
        logBtn.textContent = "Logging…";
        try {
          const payload = {
            itemName: (pr && pr.matchedName) || itemName,
            qty,
            unitEx: found ? unitEx : null,
            totalEx: found ? stackEx : null,
            category: (pr && pr.category) || itemClass || "currency",
            source: "ctrl_d"
          };
          const res = await apiCall("/api/roi/log-drop", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify(payload)
          });
          if (mySeq !== lastSeq) return;
          if (res && res.ok) {
            logBtn.classList.add("logged");
            logBtn.innerHTML = `${SVG_CHECK} Logged`;
            const loggedEx = res.drop && Number.isFinite(Number(res.drop.totalEx)) ? Number(res.drop.totalEx) : stackEx;
            if (loggedEx > 0) logBtn.title = `Logged +${loggedEx.toFixed(1)} Ex to Map ROI Ledger`;
          } else {
            logBtn.disabled = false;
            logBtn.textContent = "+ Log Drop";
          }
        } catch (_) {
          if (mySeq !== lastSeq) return;
          logBtn.disabled = false;
          logBtn.textContent = "+ Log Drop";
        }
      };
    }
  }

  // ---- Gem Advice Helpers ----
  async function fetchGemAdviceCached(kind, tier, lvl, activeProfile = "", activeGuideId = "") {
    const profKey = String(activeProfile || "").trim().toLowerCase();
    const guideKey = String(activeGuideId || "").trim().toLowerCase();
    const key = `${kind}|${tier}|${lvl}|${profKey}|${guideKey}`;
    const now = Date.now();
    const hit = gemAdviceCache.get(key);
    if (hit && (now - hit.ts) < 15000) return hit.data;
    try {
      const qs = new URLSearchParams({ kind, tier: String(tier), level: String(lvl) });
      const data = await apiCall(`/api/gem-advice?${qs}`);
      if (data && data.ok) {
        gemAdviceCache.set(key, { ts: now, data });
        if (gemAdviceCache.size > 32) {
          const firstKey = gemAdviceCache.keys().next().value;
          if (firstKey !== undefined) gemAdviceCache.delete(firstKey);
        }
        return data;
      }
    } catch (_) {}
    return null;
  }

  function resolveArcV2GemFallback(kind, lvl, st) {
    const metrics = st && st.pobCalc && st.pobCalc.metrics;
    const spiritTotal = metrics && metrics.spirit != null ? Number(metrics.spirit) : null;
    const hasStrictSp = !!(metrics && ((metrics.spiritReservedStrict != null && metrics.spiritReservedStrict > 0) || (metrics.spiritUnreservedStrict != null && metrics.spiritUnreservedStrict !== 0)));
    const spiritFree = metrics
      ? (hasStrictSp ? Number(metrics.spiritUnreservedStrict) : (metrics.spiritUnreserved != null ? Number(metrics.spiritUnreserved) : null))
      : null;
    let warning = "";
    if (kind === "spirit" && spiritFree != null && spiritFree < 30) {
      warning = `0-Headroom Spirit Warning (${spiritFree}/${spiritTotal || 0} Spirit free) — do NOT enable another 30-Spirit aura, multiplier support, or Clarity/Cannibalism/Vitality until you gain +Spirit.`;
    }
    if (kind === "support") {
      if (lvl < 20) return { advice: "Cut #1: Rapid Attacks I (G) · #2 Elemental Armament I (R) · #3 Innervate (G on Galvanic) · #4 Lightning Attunement (G on Herald). Mana tight? Efficiency I (R).", warning };
      if (lvl < 31) return { advice: "Cut #1: Fresh Clip (T2 R on Galvanic) · #2 Short Fuse I (T2 R on Voltaic Grenade) · #3 Mark of Siphoning I (B) + Prolonged Duration I (R).", warning };
      if (lvl < 45) return { advice: "Cut #1: Elemental Armament II (T2 R) · #2 Fork (T3 G on Galvanic) · #3 Mobility (T3 G) · #4 Close Combat I (T3 G on Shockburst).", warning };
      if (lvl < 65) return { advice: "Cut #1: Rapid Clip (T4 R on Galvanic!) · #2 Rapid Attacks II (T4 G) · #3 Short Fuse II + Lightning Exposure + Grounding Rod on Voltaic Grenade.", warning };
      return { advice: "T5 Endgame: Shockburst → Close Combat II + Elemental Confluence + Double Barrel III · Galvanic → Rapid Attacks II + Ele Armament II + Rapid Clip + Mobility + Fork.", warning };
    }
    if (kind === "spirit") {
      if (!warning) warning = "0-Headroom Spirit Rule: Verify free Spirit before activating a new 30-Spirit buff or flat Spirit support.";
      if (lvl < 31) return { advice: "Priority #1: Herald of Thunder (30 Spirit — Act 1 Freythorn). Wait for Act 3 Azak Bog (60 Spirit) before enabling a 2nd 30-Spirit aura.", warning };
      if (lvl < 58) return { advice: "Priority #1: Herald of Thunder (30) · #2 Wind Dancer (30 → 60/60 Sp). At 100 Sp add Clarity II (+20) + Cannibalism I (+15) = 95/100 Sp.", warning };
      return { advice: "120-Spirit Setup (Lv 58+ once gear hits 120+ Sp): Herald of Thunder (30) + Wind Dancer (30) + Combat Frenzy (30) + Charge Regulation (30 bare) = 120/120 Spirit.", warning };
    }
    if (lvl < 14) return { advice: "Pre-14: Permafrost Bolts + Frag Rounds — save Tier 5 Uncut Skill Gem for Galvanic Rounds at Lv 14.", warning };
    if (lvl < 22) return { advice: "Priority #1: Galvanic Rounds (RMB Main Clear!) — save TWO Tier 7 Uncut Gems for Voltaic Mark + Voltaic Grenade at Lv 22.", warning };
    if (lvl < 31) return { advice: "Priority #1: Voltaic Mark (Tier 7 · W · +30% Extra Light!) · #2 Voltaic Grenade (Tier 7 · Q) · #3 Galvanic Rounds.", warning };
    if (lvl < 41) return { advice: "Priority #1: Shockburst Shards (Tier 9 · 20%Q FIRST) · #2 Galvanic Rounds · #3 Voltaic Mark · #4 Voltaic Grenade.", warning };
    return { advice: "Priority #1: Shockburst Shards (20%Q FIRST) · #2 Voltaic Mark (20%Q 2nd) · #3 Galvanic Rounds (20%Q 3rd) · #4 Emergency Reload · #5 Voltaic Grenade.", warning };
  }

  function renderInlineMetaTags(items) {
    const el = document.getElementById("popTags");
    if (!items || !items.length) {
      el.className = "meta-inline";
      el.innerHTML = "";
      return;
    }
    el.innerHTML = items.map(t => {
      if (typeof t === "string") return `<span>${esc(t)}</span>`;
      return `<span class="${t.warn ? "meta-warn" : ""}">${esc(t.txt)}</span>`;
    }).join(`<span class="meta-sep">·</span>`);
    el.className = "meta-inline show";
  }

  function resetAllUiForNewItem() {
    openDrawer = "";
    activeCraftData = null;
    activeCraftFilter = "best";
    bvcFetchLoading = false;
    bvcFetchError = "";
    bvcSyncSig = "";
    bvcSyncSeq++;
    filterCountLabel = 0;
    modsCountLabel = 0;
    modCustomBounds.clear();
    pfStatusMode = "securable";
    pfCorrupted = null;
    pfSanctified = null;
    pfAnyExplicit = false;
    pfIlvlMin = null;
    syncFilterTogglePills();

    card.className = "pop-card";
    triggerRevealAnimation();
    clearItemIcon();
    setTextWithTitle("popName", "Inspecting Item…");
    setTextWithTitle("popBase", "Embedded PoB2 Engine");
    const stripEl = document.getElementById("popAffixStrip");
    stripEl.className = "affix-inline";
    stripEl.innerHTML = "";
    stripEl.title = "";

    priceTabEl.style.display = "none";
    priceTabEl.classList.remove("active");
    priceTabEl.setAttribute("aria-selected", "false");
    craftTabEl.style.display = "none";
    craftTabEl.classList.remove("active");
    craftTabEl.setAttribute("aria-selected", "false");
    historyTabEl.classList.remove("active");
    historyTabEl.setAttribute("aria-selected", "false");
    modsTabEl.style.display = "none";
    modsTabEl.classList.remove("active");
    modsTabEl.setAttribute("aria-selected", "false");
    updateTabLabels();

    filterPanelEl.classList.remove("open");
    craftDrawerEl.classList.remove("open");
    craftDrawerEl.innerHTML = "";
    historyDrawerEl.classList.remove("open");
    historyDrawerEl.innerHTML = "";
    modsDrawerEl.classList.remove("open");
    modsDrawerEl.innerHTML = "";

    document.getElementById("popMods").innerHTML = "";
    document.getElementById("popMods").style.display = "none";
    document.getElementById("popModsToolbar").style.display = "none";
    document.getElementById("popEqFilters").innerHTML = "";
    document.getElementById("popEqFilters").style.display = "none";
    document.getElementById("popBaseToggle").checked = false;

    clearLivePriceResults();

    const wEl = document.getElementById("popWarnings");
    wEl.className = "warn-banner";
    wEl.style.display = "none";
    wEl.innerHTML = "";
    document.getElementById("popFairBanner").style.display = "none";
    document.getElementById("popSlotSwitch").style.display = "none";
    document.getElementById("popSkillTargets").classList.remove("show");
    document.getElementById("popSkillPills").innerHTML = "";

    actionState = {
      mode: "trade",
      slotName: "",
      blockReason: "",
      equippedSlot: "",
      tradeEnabled: false,
      tradeLoading: true,
      showLiveCheck: false
    };
    clearEquipUndoTimers();
    equippedSlotsThisItem.clear();
    undoEquipBtn.style.display = "none";
    renderActionButtons();

    const vEl = document.getElementById("popVerdict");
    vEl.textContent = "Calculating in PoB2…";
    vEl.classList.remove("is-blocked", "is-unid");
    vEl.style.color = "#e0c793";
    setTextWithTitle("popSlotLbl", "");
    document.getElementById("popDeltas").innerHTML = POP_SKEL_KPIS;
    renderInlineMetaTags([]);
    setTextWithTitle("popPrice", "Checking live price…");
    document.getElementById("popCalcMs").textContent = "PoB2";
  }

  // ---- Unified Archetype-Exclusive Ctrl+D Router ----
  async function evaluateRaw(raw, seq) {
    if (seq !== lastSeq) return;
    clearTimeout(gemDismissTimer);
    gemDismissTimer = null;
    clearEquipUndoTimers();
    currentRaw = raw;
    currentData = null;
    currentArchetype = "";
    useFairView = false;
    rangeMode = "relaxed";
    supportTargetGroups = [];
    selectedSupportTarget = null;
    document.querySelectorAll("[data-rmode]").forEach(b => b.classList.toggle("active", b.dataset.rmode === "relaxed"));
    listingsSeq++;
    scrollEl.scrollTop = 0;
    resetAllUiForNewItem();

    // =========================================================================
    // ARCHETYPE 4a: Uncut Skill / Support / Spirit Gem
    // =========================================================================
    const uncutInfo = detectUncutGem(raw);
    if (uncutInfo) {
      currentArchetype = "uncut_gem";
      card.className = "pop-card rarity-gem";
      setPopupItemIcon(seq, [uncutInfo.name, uncutInfo.itemClass], "", uncutInfo.kind === "support");
      setTextWithTitle("popName", uncutInfo.name);
      setTextWithTitle("popBase", `${uncutInfo.itemClass} · Tier / Lv ${uncutInfo.tier}`);
      document.getElementById("popVerdict").textContent = `Uncut ${uncutInfo.kind.toUpperCase()} Gem`;
      document.getElementById("popVerdict").style.color = "#6bc490";
      const uTags = [`Tier ${uncutInfo.tier}`];
      if (uncutInfo.stackSize) uTags.push(`Stack ${uncutInfo.stackSize}`);
      renderInlineMetaTags(uTags);
      syncHeight();

      const priceQs = new URLSearchParams({
        name: uncutInfo.name, type: "", rarity: "Currency",
        itemClass: uncutInfo.itemClass, stack: String(uncutInfo.stackQty || 1)
      });
      const [st, pr] = await Promise.all([
        apiCall("/api/state").catch(() => null),
        apiCall(`/api/price?${priceQs}`).catch(() => null)
      ]);
      if (seq !== lastSeq) return;
      if (pr && pr.iconUrl) setPopupItemIcon(seq, [], pr.iconUrl);

      const lvl = (st && st.character && st.character.level) || 1;
      const cls = String((st && st.character && st.character.class) || "").trim();
      const activeProf = String((st && (st.activeProfile || st.profile)) || "").toLowerCase();
      const activeGuideId = String((st && st.activeGuideId) || "");
      const isArcMerc = (!st || !st.pobImport)
        && (activeProf === "arc_v2" || activeProf === "arc_v2_merc")
        && !activeProf.startsWith("guide:")
        && (!cls || /mercenary|gemling/i.test(cls));

      const apiAdvice = await fetchGemAdviceCached(uncutInfo.kind, uncutInfo.tier, lvl, activeProf, activeGuideId);
      if (seq !== lastSeq) return;

      let advice = "";
      let warnTxt = "";
      let sourceLbl = "Gem Advisor";
      if (apiAdvice) {
        sourceLbl = "Live Gem Advisor";
        const kindEntry = apiAdvice[uncutInfo.kind];
        if (typeof apiAdvice.advice === "string" && apiAdvice.advice.trim()) advice = apiAdvice.advice.trim();
        else if (typeof kindEntry === "string" && kindEntry.trim()) advice = kindEntry.trim();
        else if (kindEntry && typeof kindEntry === "object") {
          advice = kindEntry.advice || kindEntry.summary || kindEntry.headline || (Array.isArray(kindEntry.picks) ? kindEntry.picks.join(" · ") : "");
          if (kindEntry.warning) warnTxt = String(kindEntry.warning);
        } else if (Array.isArray(apiAdvice.picks) && apiAdvice.picks.length) {
          advice = apiAdvice.picks.map(p => (typeof p === "string" ? p : (p.label || p.name || ""))).filter(Boolean).join(" · ");
        }
        if (!warnTxt && apiAdvice.warning) warnTxt = String(apiAdvice.warning);
        if (!warnTxt && apiAdvice.spiritWarning && uncutInfo.kind === "spirit") warnTxt = String(apiAdvice.spiritWarning);
      }
      if (!advice) {
        if (isArcMerc) {
          const fb = resolveArcV2GemFallback(uncutInfo.kind, lvl, st);
          advice = fb.advice;
          if (!warnTxt && fb.warning) warnTxt = fb.warning;
        } else {
          const mainSkills = (st && st.pobCalc && Array.isArray(st.pobCalc.skills))
            ? st.pobCalc.skills.filter(s => s && s.enabled).map(s => s.label || (Array.isArray(s.gems) && s.gems[0] && s.gems[0].name) || "").filter(Boolean).slice(0, 3)
            : [];
          advice = mainSkills.length
            ? `Active PoB2 Skills: ${mainSkills.join(" · ")} — upgrade your primary DPS gem first.`
            : "Cut or upgrade your primary clearing / bossing gem (see Skills & Gems tab).";
        }
      }

      const metrics = st && st.pobCalc && st.pobCalc.metrics;
      if (uncutInfo.kind === "spirit" && metrics && metrics.spirit != null) {
        const spTotal = Math.round(fin(metrics.spirit, 0));
        const hasStrictSp = (metrics.spiritReservedStrict != null && Number(metrics.spiritReservedStrict) > 0)
          || (metrics.spiritUnreservedStrict != null && Number(metrics.spiritUnreservedStrict) !== 0);
        const spFree = Math.round(hasStrictSp
          ? fin(metrics.spiritUnreservedStrict, metrics.spiritUnreserved ?? 0)
          : fin(metrics.spiritUnreserved, 0));
        uTags.push({ txt: `Spirit Free: ${spFree}/${spTotal}`, warn: spFree < 30 });
        renderInlineMetaTags(uTags);
        if (!warnTxt && spFree < 30) {
          warnTxt = `0-Headroom Spirit Warning (${spFree}/${spTotal} Spirit free) — do NOT enable another 30-Spirit buff, multiplier support, or flat-Spirit support until you gain +Spirit.`;
        }
      }

      if (warnTxt) {
        const wEl = document.getElementById("popWarnings");
        wEl.className = "warn-banner";
        wEl.style.display = "block";
        wEl.innerHTML = `<div>${SVG_WARN} ${esc(warnTxt)}</div>`;
      }
      const dEl = document.getElementById("popDeltas");
      dEl.innerHTML = `
        <div class="kpi-cell span-2 is-msg" style="line-height:1.38;font-size:10px;color:var(--text);">${esc(advice)}</div>
        <div id="popUncutEconSlot" style="grid-column:1 / -1;"></div>
      `;
      const uncutEconSlot = document.getElementById("popUncutEconSlot");
      if (uncutEconSlot && pr && pr.found) {
        renderEconomyValuationCard(uncutEconSlot, pr, uncutInfo.name, uncutInfo.itemClass, uncutInfo.stackQty);
      }
      currentData = { price: pr, defaultTradeUrl: (pr && pr.tradeUrl) || "" };
      const stackSuffix = (pr && pr.found && uncutInfo.stackQty > 1) ? ` (×${uncutInfo.stackQty} = ${fmtUnitEx(pr.stackEx)})` : "";
      setTextWithTitle("popPrice", `${(pr && pr.label) || "Check Trade 2"}${stackSuffix}`);
      document.getElementById("popCalcMs").textContent = sourceLbl;
      setTradeBtnState(!!currentData.defaultTradeUrl, false);
      syncHeight();
      return;
    }

    // =========================================================================
    // ARCHETYPE 3: Waystones AND Precursor Tablets (Live PoB2 Danger Engine)
    // =========================================================================
    const wsDetect = detectWaystoneOrTablet(raw);
    if (wsDetect) {
      currentArchetype = "waystone";
      card.className = "pop-card";
      setPopupItemIcon(seq, [wsDetect.name, wsDetect.base, wsDetect.isWaystone ? "waystone" : ""]);
      setTextWithTitle("popName", wsDetect.name || (wsDetect.isTablet ? "Precursor Tablet" : "Waystone"));
      setTextWithTitle("popBase", wsDetect.base || wsDetect.itemClass || (wsDetect.isTablet ? "Precursor Tablet" : "Waystones"));
      document.getElementById("popVerdict").textContent = "Evaluating against PoB2…";
      document.getElementById("popVerdict").style.color = "#8ab4e6";
      syncHeight();

      const priceName = wsDetect.isTablet ? (wsDetect.base || wsDetect.name) : (wsDetect.tier > 0 ? `Waystone (Tier ${wsDetect.tier})` : (wsDetect.base || wsDetect.name));
      const priceQs = new URLSearchParams({
        name: priceName, type: wsDetect.base || "",
        rarity: wsDetect.rarity || "Currency", itemClass: wsDetect.itemClass || "Waystones"
      });
      const [ev, pr] = await Promise.all([
        apiCall("/api/waystone/evaluate", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ rawText: raw, logInspect: true })
        }).catch(() => null),
        apiCall(`/api/price?${priceQs}`).catch(() => null)
      ]);
      if (seq !== lastSeq) return;

      const verdictUp = String((ev && ev.verdict) || "SAFE").toUpperCase();
      const isTablet = Boolean((ev && ev.isTablet) || wsDetect.isTablet);

      card.className = "pop-card " + (verdictUp === "BRICK" ? "rarity-brick" : (verdictUp === "CAUTION" ? "rarity-caution" : "rarity-safe"));
      setPopupItemIcon(seq, [ev && ev.name, ev && ev.baseType, wsDetect.name, wsDetect.base, wsDetect.isWaystone ? "waystone" : ""], pr && pr.iconUrl);
      if (ev && ev.name) setTextWithTitle("popName", ev.name);
      if (ev && (ev.baseType || ev.itemClass)) {
        setTextWithTitle(
          "popBase",
          isTablet
            ? `${ev.tabletType ? `${ev.tabletType} ` : ""}Precursor Tablet`
            : `${ev.baseType || ev.itemClass}${ev.tier > 0 ? ` · Tier ${ev.tier}` : ""}`
        );
      }

      const brickMods = (ev && Array.isArray(ev.brickMods)) ? ev.brickMods : [];
      const warnMods = (ev && Array.isArray(ev.warnMods)) ? ev.warnMods : [];
      const safeMods = (ev && Array.isArray(ev.safeMods)) ? ev.safeMods : [];

      const vEl = document.getElementById("popVerdict");
      const sEl = document.getElementById("popSlotLbl");
      if (verdictUp === "BRICK") {
        vEl.textContent = `BRICK (${brickMods.length} LETHAL)`;
        vEl.style.color = "#df7878";
      } else if (verdictUp === "CAUTION") {
        vEl.textContent = `CAUTION (${warnMods.length} DANGER)`;
        vEl.style.color = "#e6b973";
      } else {
        vEl.innerHTML = `${SVG_CHECK} ${isTablet ? "SAFE TABLET" : "SAFE WAYSTONE"}`;
        vEl.style.color = "#6bc490";
      }
      setTextWithTitle(sEl, (ev && ev.suggestedAction) ? `· ${ev.suggestedAction}` : "");

      const topAlerts = [...brickMods, ...warnMods].slice(0, 3);
      const wEl = document.getElementById("popWarnings");
      if (topAlerts.length) {
        wEl.className = verdictUp === "BRICK" ? "warn-banner" : "warn-banner caution";
        wEl.style.display = "block";
        wEl.innerHTML = topAlerts.map(m =>
          `<div>${String(m.tier || "").toLowerCase() === "brick" ? SVG_X : SVG_WARN} <b>${esc(m.label)}:</b> ${esc(m.reason || m.matchedLine)}</div>`
        ).join("");
      }

      // 2-Column KPI Grid for Waystone / Tablet yields
      const kpis = [];
      if (ev) {
        if (!isTablet) {
          if (ev.tier > 0) kpis.push({ lbl: "Tier", val: `T${ev.tier}`, cls: "steel" });
          if (ev.waystoneDropPct > 0) kpis.push({ lbl: "Waystone Drop", val: `+${ev.waystoneDropPct}%`, cls: "brass" });
          if (ev.packSizePct > 0) kpis.push({ lbl: "Pack Size", val: `+${ev.packSizePct}%`, cls: "pos" });
          if (ev.itemRarityPct > 0) kpis.push({ lbl: "Item Rarity", val: `+${ev.itemRarityPct}%`, cls: "rose" });
          if (ev.itemQuantityPct > 0) kpis.push({ lbl: "Item Qty", val: `+${ev.itemQuantityPct}%`, cls: "brass" });
          if (ev.revivesAvailable != null) kpis.push({ lbl: "Revives", val: `${ev.revivesAvailable}`, cls: "neu" });
        } else {
          if (ev.tabletType) kpis.push({ lbl: "Mechanic", val: ev.tabletType, cls: "rose" });
          if (ev.tabletUses != null) kpis.push({ lbl: "Uses", val: `${ev.tabletUses}`, cls: "steel" });
          if (ev.tabletMapsInRange != null) kpis.push({ lbl: "Maps", val: `${ev.tabletMapsInRange}`, cls: "brass" });
          if (Array.isArray(ev.tabletHighlights)) {
            ev.tabletHighlights.slice(0, 3).forEach(h => kpis.push({ lbl: "Bonus", val: h, cls: "pos" }));
          }
        }
        if (ev.corrupted) kpis.push({ lbl: "Status", val: "Corrupted", cls: "neg" });
        if (ev.unidentified) kpis.push({ lbl: "Status", val: "Unidentified", cls: "amber" });
      }
      if (!kpis.length) {
        document.getElementById("popDeltas").innerHTML = `<div class="kpi-cell span-2"><span class="kpi-lbl">Evaluation</span><span class="kpi-val ${verdictUp === "SAFE" ? "pos" : "neu"}">${verdictUp === "SAFE" ? "No build-breaking mods" : "Check Mods tab"}</span></div>`;
      } else {
        const shown = kpis.slice(0, 6);
        document.getElementById("popDeltas").innerHTML = shown.map((k, i) => {
          const spanLast = (shown.length % 2 === 1 && i === shown.length - 1) ? " span-2" : "";
          return `<div class="kpi-cell${spanLast}"><span class="kpi-lbl">${esc(k.lbl)}</span><span class="kpi-val ${k.cls}">${esc(k.val)}</span></div>`;
        }).join("");
      }

      const allMatched = [...brickMods, ...warnMods, ...safeMods];
      if (allMatched.length || (ev && Array.isArray(ev.tabletHighlights) && ev.tabletHighlights.length)) {
        const modRows = allMatched.map(m => {
          const tLow = String(m.tier || "safe").toLowerCase();
          return `<div class="ws-mod-row">
            <span class="ws-tier-tag ${esc(tLow)}">${esc(tLow)}</span>
            <div style="min-width:0;flex:1;">
              <div style="color:var(--text);font-weight:600;">${esc(m.label)}${m.isOverride ? ` <span style="color:var(--rose-soft);font-size:8.4px;">(Override)</span>` : ""}</div>
              <div style="color:var(--text-2);font-size:9px;">${esc(m.reason || m.matchedLine)}</div>
            </div>
          </div>`;
        }).join("");
        const presetTag = ev && ev.presetUsed ? `Preset: ${ev.presetUsed}${ev.hasPobData ? " · PoB2" : " · Default"}` : "Waystone Profile";
        modsDrawerEl.innerHTML = `
          <div style="display:flex;justify-content:space-between;align-items:center;font-size:9px;color:var(--muted);">
            <span style="color:var(--text-2);font-weight:600;">Mod Breakdown (${allMatched.length})</span>
            <span>${esc(presetTag)}</span>
          </div>
          <div class="mods-view-list">${modRows || `<div style="font-size:9.4px;color:var(--muted);">No danger modifiers detected.</div>`}</div>
        `;
        modsCountLabel = allMatched.length;
        modsTabEl.style.display = "inline-flex";
        updateTabLabels();
      }

      currentData = { price: pr, defaultTradeUrl: (pr && pr.tradeUrl) || "" };
      setTextWithTitle("popPrice", (pr && pr.label) || "Check Trade 2");
      document.getElementById("popCalcMs").textContent = (ev && ev.hasPobData) ? "PoB2 Map Guard" : "Map Guard";
      setTradeBtnState(!!currentData.defaultTradeUrl, false);
      syncHeight();
      return;
    }

    // =========================================================================
    // ARCHETYPE 4b: Carved PoE 2 Skill / Support / Spirit Gem
    // =========================================================================
    const gemInfo = detectCarvedGem(raw);
    if (gemInfo) {
      currentArchetype = "carved_gem";
      card.className = "pop-card rarity-gem";
      setPopupItemIcon(seq, [gemInfo.name], "", gemInfo.isSupport);
      setTextWithTitle("popName", gemInfo.name);
      setTextWithTitle("popBase", gemInfo.itemClass);
      document.getElementById("popVerdict").textContent = gemInfo.isSupport ? "Carved Support Gem" : "Carved Skill Gem";
      document.getElementById("popVerdict").style.color = "#6bc490";

      const gemKpis = [];
      if (gemInfo.level > 0) gemKpis.push({ lbl: "Gem Level", val: `Lv ${gemInfo.level}`, cls: "brass" });
      if (gemInfo.quality > 0) gemKpis.push({ lbl: "Quality", val: `+${gemInfo.quality}%`, cls: "pos" });
      document.getElementById("popDeltas").innerHTML = gemKpis.length
        ? gemKpis.map((k, i) => `<div class="kpi-cell${gemKpis.length === 1 && i === 0 ? " span-2" : ""}"><span class="kpi-lbl">${esc(k.lbl)}</span><span class="kpi-val ${k.cls}">${esc(k.val)}</span></div>`).join("")
        : "";

      actionState.mode = "gem";
      renderActionButtons();
      syncHeight();

      const pricePromise = apiCall(`/api/price?${new URLSearchParams({ name: gemInfo.name, type: "", rarity: "Gem", itemClass: gemInfo.itemClass })}`).catch(() => null);
      const targetsPromise = gemInfo.isSupport ? loadSupportTargetGroups(seq) : Promise.resolve();
      const [pr] = await Promise.all([pricePromise, targetsPromise]);
      if (seq !== lastSeq) return;
      if (pr && pr.iconUrl) setPopupItemIcon(seq, [], pr.iconUrl);

      currentData = { price: pr, defaultTradeUrl: pr && pr.tradeUrl ? pr.tradeUrl : "" };
      setTextWithTitle("popPrice", (pr && pr.label) || "Check Trade 2");
      document.getElementById("popCalcMs").textContent = "Gem Scanner";
      setTradeBtnState(!!currentData.defaultTradeUrl, false);
      syncHeight();
      return;
    }

    // =========================================================================
    // ARCHETYPE 4c: Currency / Rune / Soul Core / Omen / Essence / Fragment
    // =========================================================================
    const bulkInfo = detectBulkOrCurrencyItem(raw);
    if (bulkInfo) {
      currentArchetype = "currency";
      card.className = "pop-card rarity-currency";
      setPopupItemIcon(seq, [bulkInfo.name, bulkInfo.base]);
      setTextWithTitle("popName", bulkInfo.name);
      setTextWithTitle("popBase", bulkInfo.itemClass || bulkInfo.rarity || "Currency / Tradeable");
      document.getElementById("popVerdict").textContent = bulkInfo.stackQty > 1
        ? `Stack Valuation (×${bulkInfo.stackQty})`
        : "Live Market Valuation";
      document.getElementById("popVerdict").style.color = "#e0c793";
      const bTags = [];
      if (bulkInfo.stackSize) bTags.push(`Stack ${bulkInfo.stackSize}`);
      if (bulkInfo.itemLevel > 0) bTags.push(`ilvl ${bulkInfo.itemLevel}`);
      renderInlineMetaTags(bTags);
      syncHeight();

      const qs = new URLSearchParams({
        name: bulkInfo.name,
        type: bulkInfo.base || "",
        rarity: bulkInfo.rarity || "Currency",
        itemClass: bulkInfo.itemClass || "Stackable Currency",
        stack: String(bulkInfo.stackQty || 1)
      });
      const pr = await apiCall(`/api/price?${qs}`).catch(() => null);
      if (seq !== lastSeq) return;
      if (pr && pr.iconUrl) setPopupItemIcon(seq, [], pr.iconUrl);

      const tradeUrl = (pr && pr.tradeUrl) || "";
      currentData = { price: pr, defaultTradeUrl: tradeUrl };
      renderEconomyValuationCard(document.getElementById("popDeltas"), pr, bulkInfo.name, bulkInfo.itemClass, bulkInfo.stackQty);

      if (pr && pr.found) {
        setTextWithTitle(
          "popPrice",
          bulkInfo.stackQty > 1
            ? `Stack: ${fmtUnitEx(pr.stackEx)}${fin(pr.stackDiv, 0) >= 0.05 ? ` (${fin(pr.stackDiv, 0).toFixed(2)} Div)` : ""}`
            : (pr.label || fmtUnitEx(pr.unitEx))
        );
      } else {
        setTextWithTitle("popPrice", (pr && pr.label) || "Check Trade 2");
      }
      document.getElementById("popCalcMs").textContent = (pr && pr.source) ? String(pr.source) : "Live Pricing";
      setTradeBtnState(!!tradeUrl, false);
      syncHeight();
      return;
    }

    // =========================================================================
    // ARCHETYPE 2: Craftable White Base
    // =========================================================================
    const craftBase = detectCraftableBase(raw);
    if (craftBase) {
      currentArchetype = "craft_base";
      const isMagic = craftBase.rarity.toLowerCase() === "magic";
      card.className = `pop-card ${isMagic ? "rarity-magic" : ""}`;
      setPopupItemIcon(seq, [craftBase.base, craftBase.name]);
      setTextWithTitle("popName", craftBase.name || craftBase.base);
      setTextWithTitle("popBase", `${craftBase.base || craftBase.itemClass}${craftBase.itemLevel > 0 ? ` · ilvl ${craftBase.itemLevel}` : ""}`);
      renderAffixStrip(raw, craftBase.rarity, craftBase.itemClass);
      document.getElementById("popVerdict").textContent = isMagic ? "MAGIC CRAFT BASE" : "WHITE CRAFT BASE";
      document.getElementById("popVerdict").style.color = isMagic ? "#8ab4e6" : "#e0c793";
      setTextWithTitle("popSlotLbl", "Computing PoB2 Craft EV…");
      syncHeight();

      const priceQs = new URLSearchParams({
        name: craftBase.base || craftBase.name,
        type: craftBase.base || craftBase.name,
        rarity: craftBase.rarity,
        itemClass: craftBase.itemClass
      });
      const [craftRes, pr] = await Promise.all([
        apiCall("/api/calc/craft-analysis", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ rawText: raw, mode: "quick" })
        }).catch(() => null),
        apiCall(`/api/price?${priceQs}`).catch(() => null)
      ]);
      if (seq !== lastSeq) return;
      if (pr && pr.iconUrl) setPopupItemIcon(seq, [], pr.iconUrl);

      if (craftRes && craftRes.booting && !craftRes.ok) {
        bootRetries++;
        if (bootRetries <= 25) {
          setTextWithTitle("popSlotLbl", `PoB2 warming up (${bootRetries}/25)…`);
          clearTimeout(retryTimer);
          retryTimer = setTimeout(() => evaluateRaw(raw, seq), 550);
          return;
        }
      }
      bootRetries = 0;

      const tradeUrl = (pr && pr.tradeUrl) || "";
      currentData = { price: pr, defaultTradeUrl: tradeUrl };

      if (craftRes && craftRes.ok && craftRes.craftable) {
        const key = `${seq}|${craftRes.slotName || ""}`;
        craftCache.set(key, craftRes);
        activeCraftData = craftRes;
        renderAffixStrip(raw, craftBase.rarity, craftBase.itemClass, craftRes);

        const topAct = Array.isArray(craftRes.actions) ? craftRes.actions[0] : null;
        const evLine = formatActionEvLine(topAct);
        const isWeighted = String(craftRes.weightMode || "").toLowerCase() === "weighted";

        setTextWithTitle("popSlotLbl", craftRes.slotName ? `→ ${craftRes.slotName} Base` : "");
        const kpis = [];
        if (topAct) {
          kpis.push({ lbl: "Best Craft", val: evLine.title, cls: "rose", span: true });
          if (Math.abs(fin(topAct.evDpsPct, 0)) >= 0.05) kpis.push({ lbl: "EV DPS", val: fmtPct(topAct.evDpsPct), cls: fin(topAct.evDpsPct, 0) >= 0 ? "pos" : "neg" });
          if (Math.abs(fin(topAct.evEhpPct, 0)) >= 0.1) kpis.push({ lbl: "EV eHP", val: fmtPct(topAct.evEhpPct), cls: fin(topAct.evEhpPct, 0) >= 0 ? "pos" : "neg" });
          kpis.push({ lbl: "Hit Rate", val: `${Math.round(fin(topAct.hitChancePct, 0))}%`, cls: "steel" });
          const cStr = fmtExCost(topAct.costEx, topAct.costDiv);
          if (cStr) kpis.push({ lbl: "Est. Cost", val: cStr, cls: "brass" });
        }
        kpis.push({ lbl: "Weights", val: isWeighted ? "Weighted" : "Est. Pool", cls: isWeighted ? "steel" : "neu" });
        document.getElementById("popDeltas").innerHTML = kpis.slice(0, 6).map(k =>
          `<div class="kpi-cell${k.span ? " span-2" : ""}"><span class="kpi-lbl">${esc(k.lbl)}</span><span class="kpi-val ${k.cls}">${esc(k.val)}</span></div>`
        ).join("");

        if (Array.isArray(craftRes.ilvlBreakpoints) && craftRes.ilvlBreakpoints.length) {
          const wEl = document.getElementById("popWarnings");
          wEl.className = "warn-banner caution";
          wEl.style.display = "block";
          wEl.innerHTML = craftRes.ilvlBreakpoints.slice(0, 2).map(bp =>
            `<div>${SVG_ARROW_UP} ${esc(bp.summary || `ilvl ${craftRes.itemLevel} → ${bp.text || bp.affix} @ ilvl ${bp.level}`)}</div>`
          ).join("");
        }

        const baseTags = [];
        if (craftRes.itemLevel > 0) baseTags.push(`ilvl ${craftRes.itemLevel}`);
        if (craftRes.openPrefixes > 0) baseTags.push(`${craftRes.openPrefixes} Open P`);
        if (craftRes.openSuffixes > 0) baseTags.push(`${craftRes.openSuffixes} Open S`);
        if (craftRes.evaluatedGroups > 0) baseTags.push(`${craftRes.evaluatedGroups} Families`);
        renderInlineMetaTags(baseTags);

        renderCraftDrawerContent(craftRes);
        craftTabEl.style.display = "inline-flex";
        document.getElementById("popCalcMs").textContent = `${craftRes.cached ? "cached" : `${craftRes.elapsedMs || 0}ms`} · PoB2 Craft`;
      } else {
        setTextWithTitle("popSlotLbl", "");
        document.getElementById("popDeltas").innerHTML = `<div class="kpi-cell span-2 is-msg"><span class="kpi-lbl">${esc((craftRes && (craftRes.lockReason || craftRes.error)) || "Base Ready for Crafting")}</span></div>`;
        document.getElementById("popCalcMs").textContent = "Craft Base";
      }

      setTextWithTitle("popPrice", (pr && pr.found && pr.label) ? `Base: ${pr.label}` : "Base: Check Trade 2");
      setTradeBtnState(!!tradeUrl, false);
      syncHeight();
      return;
    }

    // =========================================================================
    // ARCHETYPE 1: Equippable Gear (Rare / Unique / Magic / Flask / Charm)
    // =========================================================================
    currentArchetype = "gear";
    const hdrPreview = parseRawHeader(raw);
    if (hdrPreview.name || hdrPreview.base) {
      setPopupItemIcon(seq, [hdrPreview.name, hdrPreview.base]);
    }
    let res = null;
    try {
      res = await apiCall("/api/calc/compare", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ rawText: raw, mirrorToInspector: true })
      });
    } catch (err) {
      if (seq !== lastSeq) return;
      setTextWithTitle("popName", "Comparison Failed");
      setTextWithTitle("popBase", "Local Engine IPC Error");
      document.getElementById("popVerdict").textContent = "Unavailable";
      document.getElementById("popVerdict").style.color = "#df7878";
      document.getElementById("popDeltas").innerHTML = "";
      const wEl = document.getElementById("popWarnings");
      wEl.className = "warn-banner";
      wEl.style.display = "block";
      wEl.innerHTML = `${SVG_WARN} ${esc(String(err || "Could not reach PoB2 engine"))}`;
      setTextWithTitle("popPrice", "—");
      setTradeBtnState(false, false);
      syncHeight();
      return;
    }

    if (seq !== lastSeq) return;

    if (!res || (!res.ok && res.booting)) {
      bootRetries++;
      if (bootRetries > 25) {
        setTextWithTitle("popName", "PoB2 Engine Timed Out");
        setTextWithTitle("popBase", "Press Ctrl+D again once engine is ready");
        document.getElementById("popVerdict").textContent = "Still Booting";
        document.getElementById("popVerdict").style.color = "#df7878";
        setTextWithTitle("popSlotLbl", "");
        document.getElementById("popDeltas").innerHTML = "";
        setTradeBtnState(false, false);
        syncHeight();
        return;
      }
      document.getElementById("popVerdict").textContent = "PoB2 Engine Warming Up…";
      setTextWithTitle("popSlotLbl", `Retrying (${bootRetries}/25)`);
      clearTimeout(retryTimer);
      retryTimer = setTimeout(() => evaluateRaw(raw, seq), 550);
      syncHeight();
      return;
    }
    bootRetries = 0;

    currentData = res;
    updateDivineRateFromObj(res);
    const cmp = res.compare || {};
    const p = cmp.parsedItem;
    if (!p) {
      const hdr = parseRawHeader(raw);
      const isRawUnid = /^Unidentified$/im.test(raw || "");
      card.className = isRawUnid ? "pop-card rarity-caution" : "pop-card";
      setPopupItemIcon(seq, [hdr.name, hdr.base], (res.price && res.price.iconUrl) || res.iconUrl || "");
      setTextWithTitle("popName", hdr.name || "Non-Equippable Item");
      setTextWithTitle("popBase", hdr.itemClass || cmp.error || res.error || "Non-Equippable Item");
      renderAffixStrip(raw, hdr.rarity, hdr.itemClass);
      const vEl = document.getElementById("popVerdict");
      if (isRawUnid) {
        vEl.textContent = "UNIDENTIFIED";
        vEl.classList.add("is-unid");
        vEl.style.color = "#e6b973";
        const wEl = document.getElementById("popWarnings");
        wEl.className = "warn-banner caution";
        wEl.style.display = "block";
        wEl.innerHTML = `<div>${SVG_WARN} UNIDENTIFIED — Identify in-game before comparing</div>`;
        document.getElementById("popDeltas").innerHTML = `<div class="kpi-cell span-2 is-msg"><span class="kpi-lbl">Identify in-game before comparing</span></div>`;
      } else {
        vEl.textContent = "Live Market Valuation";
        document.getElementById("popDeltas").innerHTML = "";
      }
      setTextWithTitle("popPrice", (res.price && res.price.label) || "Check Trade 2");
      document.getElementById("popCalcMs").textContent = (res.price && res.price.source) ? String(res.price.source) : "Live Pricing";
      const fallbackUrl = res.defaultTradeUrl || (res.price && res.price.tradeUrl) || "";
      currentData.defaultTradeUrl = fallbackUrl;
      setTradeBtnState(!!fallbackUrl, false);
      syncHeight();
      return;
    }

    const rarLow = String(p.rarity || "rare").toLowerCase();
    const isUnique = rarLow === "unique" || rarLow === "relic";
    card.className = "pop-card " + (isUnique ? "rarity-unique" : (rarLow === "magic" ? "rarity-magic" : ""));
    const explicitIcon = p.iconUrl || res.iconUrl || (res.price && res.price.iconUrl) || "";
    const iconCands = isUnique ? [p.title, p.name, p.baseName] : [p.baseName, p.name, p.title];
    setPopupItemIcon(seq, iconCands, explicitIcon);

    const dispName = p.title || p.name || p.baseName;
    const dispBase = (p.baseName && p.baseName !== dispName) ? p.baseName : (p.itemType || p.baseName || "");
    setTextWithTitle("popName", dispName);
    setTextWithTitle("popBase", dispBase);

    // Inline muted mono affix summary in header
    const affixInfo = renderAffixStrip(raw, p.rarity, p.itemType || "", null, p);

    // Pre-seed Sanctified filter if inspected item is Sanctified
    if (p.sanctified || affixInfo.sanctified) {
      pfSanctified = true;
      syncFilterTogglePills();
    }

    // Craft Odds Tab visibility gate (0ms overhead until user clicks)
    const showCraft = isCraftPillEligible(raw, p, affixInfo);
    craftTabEl.style.display = showCraft ? "inline-flex" : "none";

    // Populate Mods tab for gear inspection
    renderGearModsDrawer(p, affixInfo);

    // Fold passive item stats into one quiet muted inline row
    const metaItems = [];
    if (p.weapon && p.weapon.totalDps > 0) {
      metaItems.push(`${p.weapon.totalDps.toFixed(1)} DPS`, `${p.weapon.attackRate.toFixed(2)} APS`);
      if (p.weapon.critChance > 0) metaItems.push(`${p.weapon.critChance.toFixed(1)}% Crit`);
    }
    if (p.armour) {
      if (p.armour.armour > 0) metaItems.push(`${p.armour.armour} AR`);
      if (p.armour.evasion > 0) metaItems.push(`${p.armour.evasion} EV`);
      if (p.armour.energyShield > 0) metaItems.push(`${p.armour.energyShield} ES`);
      if (p.armour.ward > 0) metaItems.push(`${p.armour.ward} Ward`);
      if (p.armour.blockChance > 0) metaItems.push(`${p.armour.blockChance}% Block`);
    }
    if (p.spiritValue > 0) metaItems.push(`${p.spiritValue} Spirit`);
    if (p.charmLimit > 0) metaItems.push(`${p.charmLimit} Charm${p.charmLimit > 1 ? "s" : ""}`);
    if (p.sockets > 0) metaItems.push(`${p.sockets}S`);
    if (p.itemLevel > 0) metaItems.push(`ilvl ${p.itemLevel}`);
    if (p.unparsedModCount > 0) {
      metaItems.push({ txt: `${p.unparsedModCount} unparsed`, warn: true });
    }
    renderInlineMetaTags(metaItems.slice(0, 7));

    // Multi-slot switcher (with Per-Slot Fair Compare via cmp.fairCompareBySlot!)
    const slots = Array.isArray(cmp.allSlots) ? cmp.allSlots : [];
    const swEl = document.getElementById("popSlotSwitch");
    activeSlotIdx = 0;
    if (cmp.best && slots.length > 0) {
      const idx = slots.findIndex(s => s.slotName === cmp.best.slotName);
      if (idx >= 0) activeSlotIdx = idx;
    }
    if (slots.length > 1) {
      swEl.style.display = "flex";
      swEl.innerHTML = slots.map((s, i) =>
        `<button type="button" class="slot-pill ${i === activeSlotIdx ? "active" : ""}" data-sidx="${i}">${esc(s.slotName)}</button>`
      ).join("");
      swEl.querySelectorAll("[data-sidx]").forEach(b => {
        b.onclick = () => {
          activeSlotIdx = Number(b.dataset.sidx);
          const nextSlot = slots[activeSlotIdx];
          const nextSlotName = (nextSlot && nextSlot.slotName) || "";
          const cachedCraft = craftCache.get(`${lastSeq}|${nextSlotName}`) || null;
          activeCraftData = cachedCraft;
          bvcFetchError = "";
          bvcSyncSig = "";
          bvcSyncSeq++;
          const nextFc = resolveFairCompareForSlot(cmp, nextSlotName);
          useFairView = shouldAutoEnableFairView(nextSlot, nextFc, p, cmp);
          swEl.querySelectorAll("[data-sidx]").forEach(x => x.classList.toggle("active", Number(x.dataset.sidx) === activeSlotIdx));
          renderSlotDelta(nextSlot);
          if (lastLiveCheckResult && lastLiveCheckResult.ok !== false && valCardEl.classList.contains("show") && !(openDrawer === "craft" && cachedCraft)) {
            renderLiveValuationAndListings(lastLiveCheckResult, false, false);
          }
        };
      });
    } else {
      swEl.style.display = "none";
    }

    actionState.showLiveCheck = !affixInfo.unidentified && !p.unidentified;
    const initSlot = slots[activeSlotIdx] || cmp.best || null;
    const initFc = resolveFairCompareForSlot(cmp, initSlot && initSlot.slotName);
    useFairView = shouldAutoEnableFairView(initSlot, initFc, p, cmp);
    renderSlotDelta(initSlot);
    renderMatchedMods(false);

    const pr = res.price || {};
    setTextWithTitle("popPrice", pr.label || "Check Trade 2");
    document.getElementById("popCalcMs").textContent = `${cmp.cached ? "cached" : `${cmp.calcMs || 0}ms`} · PoB2`;
    setTradeBtnState(true, false);
    syncHeight();
  }

  async function refresh(force = false) {
    if (!force && document.hidden) return;
    try {
      const d = await apiCall("/api/popup-item");
      if (!d || !d.ok || !d.raw || d.seq === lastSeq) return;
      lastSeq = d.seq;
      bootRetries = 0;
      clearTimeout(retryTimer);
      await evaluateRaw(d.raw, d.seq);
    } catch (_) {}
  }

  window.__omenEvaluateRaw = (raw) => {
    lastSeq += 1;
    bootRetries = 0;
    clearTimeout(retryTimer);
    return evaluateRaw(raw, lastSeq);
  };
  document.addEventListener("visibilitychange", () => { if (!document.hidden) refresh(true); });
  window.addEventListener("focus", () => refresh(true));
  refresh(true);
  setInterval(() => refresh(false), 350);
})();
