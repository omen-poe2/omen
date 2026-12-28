/* ==========================================================================
   Omen v8.8.0 — Stash & Reward Lens + Currency Exchange & Mechanic Cheat-Sheets
   100% GGG ToS-Safe: Manual user-initiated Ctrl+V paste (ONLY when active),
   drag-and-drop, or file upload. Zero screen scraping, zero overlays.
   ========================================================================== */
((globalScope) => {
  "use strict";

  const MAX_IMAGE_BYTES = 20 * 1024 * 1024;
  const ALLOWED_IMAGE_MIMES = ["image/png", "image/jpeg", "image/jpg", "image/webp"];
  const ALLOWED_IMAGE_EXT_RE = /\.(png|jpe?g|webp)$/i;

  const LENS_MODES = [
    { id: "auto", label: "Auto" },
    { id: "stash", label: "Stash" },
    { id: "inventory", label: "Inventory" },
    { id: "reward", label: "Reward / Ritual" },
    { id: "quad", label: "Quad 24x24" }
  ];

  const VALUE_FILTERS = [
    { id: "all", label: "All" },
    { id: "1ex", label: ">= 1 Ex" },
    { id: "1chaos", label: ">= 1 Chaos" },
    { id: "0.1div", label: ">= 0.1 Div" },
    { id: "build", label: "Build Matches" }
  ];

  const DEFAULT_MECHANIC_DEFS = [
    { id: "currency", label: "Currency", subtitle: "Core orbs, jewellers, fracturing & mirrors" },
    { id: "ritual", label: "Ritual Omens", subtitle: "Omens, Sagas & Audience with the King" },
    { id: "expedition", label: "Expedition", subtitle: "Verisium, Alloys, Flux, Crests & Logbooks" },
    { id: "abyss", label: "Abyss", subtitle: "Desecration Bones & Abyssal crafting mats" },
    { id: "breach", label: "Breach", subtitle: "Catalysts, Breach Splinters & Breachstones" },
    { id: "delirium", label: "Delirium", subtitle: "PoE 2 1.0 Liquid Emotions & Simulacrum" },
    { id: "forgemarks", label: "Forgemarks & Idols", subtitle: "Bloodvials, Sanguar oils & Idols" },
    { id: "runes", label: "Runes & Cores", subtitle: "Socketable Runes & Soul Cores" },
    { id: "essences", label: "Essences", subtitle: "Normal, Greater, Perfect & Sanguar Essences" },
    { id: "tablets", label: "Tablets", subtitle: "Precursor & Unique Atlas Tablets" },
    { id: "temple", label: "Vaal Temple", subtitle: "Infusers, Destabilisers, Theses & Lineage" },
    { id: "uniques", label: "Top Uniques", subtitle: "Highest-value Uniques (floor variant)" }
  ];

  // ==========================================================================
  // PURE HELPERS (Exported on window.OmenLensHelpers & module.exports for tests)
  // ==========================================================================

  function roundN(v, digits) {
    const n = Number(v);
    if (!Number.isFinite(n)) return 0;
    const f = Math.pow(10, digits);
    return Math.round(n * f) / f;
  }

  function safeRates(divEx, chaosPerDiv) {
    const d = Number(divEx);
    const c = Number(chaosPerDiv);
    const safeDivEx = Number.isFinite(d) && d > 0.5 ? d : 300;
    const safeCpd = Number.isFinite(c) && c > 0.5 ? c : 20;
    return {
      divEx: safeDivEx,
      chaosPerDiv: safeCpd,
      exPerChaos: safeDivEx / safeCpd
    };
  }

  function normalizeUnitKey(unit) {
    const u = String(unit || "div").trim().toLowerCase();
    if (u === "div" || u === "divine" || u === "d") return "div";
    if (u === "chaos" || u === "c") return "chaos";
    if (u === "ex" || u === "exalted" || u === "e") return "ex";
    return "div";
  }

  function convertCurrencyAmount(amount, fromUnit, divEx, chaosPerDiv) {
    const rates = safeRates(divEx, chaosPerDiv);
    const amt = Number(amount);
    if (!Number.isFinite(amt) || amt <= 0) {
      return {
        div: 0,
        chaos: 0,
        ex: 0,
        divEx: rates.divEx,
        chaosPerDiv: rates.chaosPerDiv,
        exPerChaos: roundN(rates.exPerChaos, 2)
      };
    }
    const unit = normalizeUnitKey(fromUnit);
    let exRaw = 0;
    if (unit === "div") exRaw = amt * rates.divEx;
    else if (unit === "chaos") exRaw = amt * rates.exPerChaos;
    else exRaw = amt;

    return {
      div: roundN(exRaw / rates.divEx, 4),
      chaos: roundN(exRaw / rates.exPerChaos, 2),
      ex: roundN(exRaw, 2),
      divEx: rates.divEx,
      chaosPerDiv: rates.chaosPerDiv,
      exPerChaos: roundN(rates.exPerChaos, 2)
    };
  }

  function formatCompactNum(n, maxDecimals = 2) {
    const num = Number(n);
    if (!Number.isFinite(num)) return "0";
    if (Math.abs(num) >= 100) return Math.round(num).toLocaleString("en-US");
    const s = num.toFixed(maxDecimals);
    return s.replace(/\.0+$/, "").replace(/(\.\d*[1-9])0+$/, "$1");
  }

  function formatLensPrice(exVal, divEx, chaosPerDiv) {
    const ex = Number(exVal);
    if (!Number.isFinite(ex) || ex <= 0) return "?";
    const rates = safeRates(divEx, chaosPerDiv);
    const div = ex / rates.divEx;
    if (div >= 1) {
      if (div >= 100) return `${Math.round(div)} Div`;
      return `${formatCompactNum(div, 2)} Div`;
    }
    const chaos = div * rates.chaosPerDiv;
    if (chaos >= 1) {
      if (chaos >= 10) return `${Math.round(chaos)} Chaos`;
      return `${chaos.toFixed(1)} Chaos`;
    }
    if (ex >= 10) return `${Math.round(ex)} Ex`;
    if (ex >= 0.95) return `${ex.toFixed(1)} Ex`;
    if (ex >= 0.01) return `${ex.toFixed(2)} Ex`;
    return "<0.01 Ex";
  }

  function formatLensTotalPrice(exVal, divEx, chaosPerDiv) {
    const base = formatLensPrice(exVal, divEx, chaosPerDiv);
    const ex = Number(exVal);
    if (!Number.isFinite(ex) || ex <= 0) return base;
    const rates = safeRates(divEx, chaosPerDiv);
    const div = ex / rates.divEx;
    if (div >= 1) return base;
    const chaos = div * rates.chaosPerDiv;
    if (chaos >= 1 && ex >= 10) {
      return `${base} · ${Math.round(ex)} Ex`;
    }
    return base;
  }

  function formatShortPillPrice(exVal, divEx, chaosPerDiv) {
    const ex = Number(exVal);
    if (!Number.isFinite(ex) || ex <= 0) return "?";
    const rates = safeRates(divEx, chaosPerDiv);
    const div = ex / rates.divEx;
    if (div >= 1) return `${formatCompactNum(div, div >= 10 ? 1 : 2)}d`;
    if (div >= 0.5) return `${formatCompactNum(div, 2)}d`;
    const chaos = div * rates.chaosPerDiv;
    if (chaos >= 1) return `${chaos >= 10 ? Math.round(chaos) : chaos.toFixed(1)}c`;
    if (ex >= 1) return `${ex >= 10 ? Math.round(ex) : ex.toFixed(1)}e`;
    return "<1e";
  }

  function normalizePanelId(raw) {
    const s = String(raw || "stash").trim().toLowerCase();
    if (s.includes("reward") || s.includes("ritual") || s.includes("expedition") || s.includes("vendor") || s.includes("favour")) {
      return "reward";
    }
    if (s.includes("inv")) return "inventory";
    return "stash";
  }

  function panelLabelFromId(id) {
    if (id === "inventory") return "Inventory";
    if (id === "reward") return "Reward";
    return "Stash";
  }

  function deriveTier(totalEx, divEx, chaosPerDiv, explicitTier) {
    const t = String(explicitTier || "").trim().toLowerCase();
    if (t === "div" || t === "chaos" || t === "ex" || t === "low") return t;
    const rates = safeRates(divEx, chaosPerDiv);
    const ex = Number(totalEx || 0);
    if (ex >= rates.divEx * 0.5) return "div";
    if (ex >= rates.exPerChaos) return "chaos";
    if (ex >= 1) return "ex";
    return "low";
  }

  function clamp01(n) {
    const v = Number(n);
    if (!Number.isFinite(v)) return 0;
    return Math.max(0, Math.min(1, v));
  }

  function normalizeRectNorm(raw, imgW, imgH) {
    if (Array.isArray(raw) && raw.length >= 4) {
      const nx = clamp01(raw[0]);
      const ny = clamp01(raw[1]);
      const nw = Math.max(0.01, Math.min(1 - nx, Number(raw[2]) || 0.04));
      const nh = Math.max(0.01, Math.min(1 - ny, Number(raw[3]) || 0.06));
      return [nx, ny, nw, nh];
    }
    if (raw && typeof raw === "object") {
      const rx = Number(raw.nx ?? raw.x ?? 0);
      const ry = Number(raw.ny ?? raw.y ?? 0);
      const rw = Number(raw.nw ?? raw.w ?? raw.width ?? 0.04);
      const rh = Number(raw.nh ?? raw.h ?? raw.height ?? 0.06);
      const isPixel = (rx > 1 || ry > 1 || rw > 1 || rh > 1) && imgW > 0 && imgH > 0;
      const nx = clamp01(isPixel ? rx / imgW : rx);
      const ny = clamp01(isPixel ? ry / imgH : ry);
      const nw = Math.max(0.01, Math.min(1 - nx, isPixel ? rw / imgW : rw));
      const nh = Math.max(0.01, Math.min(1 - ny, isPixel ? rh / imgH : rh));
      return [nx, ny, nw, nh];
    }
    return null;
  }

  function buildFallbackTradeUrl(league, name, baseType) {
    const lg = String(league || "Standard").trim() || "Standard";
    const term = String(name || baseType || "").trim();
    if (!term) return `https://www.pathofexile.com/trade2/search/poe2/${encodeURIComponent(lg)}`;
    const q = {
      query: {
        status: { option: "online" },
        type: term
      },
      sort: { price: "asc" }
    };
    return `https://www.pathofexile.com/trade2/search/poe2/${encodeURIComponent(lg)}?q=${encodeURIComponent(JSON.stringify(q))}`;
  }

  function validateImageFile(file) {
    if (!file || typeof file !== "object") {
      return { ok: false, error: "No screenshot image provided." };
    }
    const mime = String(file.type || "").trim().toLowerCase();
    const name = String(file.name || "").trim();
    const hasAllowedMime = mime ? ALLOWED_IMAGE_MIMES.includes(mime) : false;
    const hasAllowedExt = !mime && ALLOWED_IMAGE_EXT_RE.test(name);
    if (!hasAllowedMime && !hasAllowedExt) {
      return {
        ok: false,
        error: "Unsupported file format. Please paste or upload a PNG, JPG, or WebP screenshot."
      };
    }
    const size = Number(file.size);
    if (Number.isFinite(size)) {
      if (size <= 0) {
        return { ok: false, error: "Image file is empty." };
      }
      if (size > MAX_IMAGE_BYTES) {
        return {
          ok: false,
          error: `Screenshot is too large (${(size / (1024 * 1024)).toFixed(1)} MB). Max size is 20 MB.`
        };
      }
    }
    return { ok: true, mime: mime || "image/png", size: Number.isFinite(size) ? size : 0 };
  }

  function selectBestPick(items) {
    if (!Array.isArray(items) || !items.length) return null;
    const flagged = items.filter((it) => it && it.isBestPick === true);
    const pool = flagged.length ? flagged : items.filter(Boolean);
    if (!pool.length) return null;
    let best = pool[0];
    for (let i = 1; i < pool.length; i++) {
      const cand = pool[i];
      const bVal = Number(best.totalEx || 0);
      const cVal = Number(cand.totalEx || 0);
      if (cVal !== bVal) {
        if (cVal > bVal) best = cand;
        continue;
      }
      const bRel = best.buildRelevant ? 1 : 0;
      const cRel = cand.buildRelevant ? 1 : 0;
      if (cRel !== bRel) {
        if (cRel > bRel) best = cand;
        continue;
      }
      const bConf = Number(best.confidence || 0);
      const cConf = Number(cand.confidence || 0);
      if (cConf !== bConf) {
        if (cConf > bConf) best = cand;
        continue;
      }
      if (String(cand.name || "").localeCompare(String(best.name || "")) < 0) {
        best = cand;
      }
    }
    return best;
  }

  function normalizeScanPayload(raw, fallbackRates = {}) {
    const src = raw && typeof raw === "object" ? raw : {};
    const rates = safeRates(
      src.divinePrice ?? fallbackRates.divEx,
      src.chaosPerDiv ?? fallbackRates.chaosPerDiv
    );
    const league = String(src.league || fallbackRates.league || "PoE 2").trim();
    const imgW = Number(src.imageWidth || src.width || 1280) || 1280;
    const imgH = Number(src.imageHeight || src.height || 720) || 720;
    const rawItems = Array.isArray(src.items) ? src.items : [];
    const explicitBestId = src.bestPickId || (src.bestPick && src.bestPick.id) || "";

    const items = rawItems
      .filter((it) => it && typeof it === "object" && (it.name || it.itemName))
      .map((it, idx) => {
        const id = String(it.id || `slot-${idx}`);
        const name = String(it.name || it.itemName || "Unknown Item").trim();
        const baseType = String(it.baseType || "").trim();
        const category = String(it.category || "currency").trim();
        const panel = normalizePanelId(it.panel || it.panelType || "stash");
        const panelLabel = String(it.panelLabel || panelLabelFromId(panel)).trim();
        const count = Math.max(1, Math.round(Number(it.count ?? it.stack ?? it.qty ?? 1) || 1));
        const rawUnitEx = Number(it.unitEx ?? it.priceEx ?? 0);
        const rawTotalEx = Number(it.totalEx ?? 0);
        const unitEx = rawUnitEx > 0 ? rawUnitEx : (rawTotalEx > 0 ? rawTotalEx / count : 0);
        const totalEx = rawTotalEx > 0 ? rawTotalEx : unitEx * count;
        const unitChaos = Number(it.unitChaos) > 0 ? Number(it.unitChaos) : roundN(unitEx / rates.exPerChaos, 2);
        const totalChaos = Number(it.totalChaos) > 0 ? Number(it.totalChaos) : roundN(totalEx / rates.exPerChaos, 2);
        const unitDiv = Number(it.unitDiv) > 0 ? Number(it.unitDiv) : roundN(unitEx / rates.divEx, 4);
        const totalDiv = Number(it.totalDiv) > 0 ? Number(it.totalDiv) : roundN(totalEx / rates.divEx, 4);
        const rawConf = Number(it.confidence ?? it.score ?? 0);
        const confidence = rawConf > 1 ? Math.min(1, rawConf / 100) : Math.max(0, rawConf);
        const tier = deriveTier(totalEx, rates.divEx, rates.chaosPerDiv, it.tier);
        const hasRustUnitPrice = typeof it.unitPriceLabel === "string" && it.unitPriceLabel.trim().length > 0;
        const priceLabel = hasRustUnitPrice
          ? it.unitPriceLabel.trim()
          : String(it.priceLabel || formatLensPrice(unitEx, rates.divEx, rates.chaosPerDiv));
        const totalPriceLabel = String(
          it.totalPriceLabel ||
            (hasRustUnitPrice && it.priceLabel
              ? it.priceLabel
              : (count > 1 ? formatLensPrice(totalEx, rates.divEx, rates.chaosPerDiv) : priceLabel))
        );
        const pillLabel = String(it.pillLabel || formatShortPillPrice(totalEx, rates.divEx, rates.chaosPerDiv));
        const rectNorm = normalizeRectNorm(it.rectNorm || it.rect, imgW, imgH);
        const buildRelevant = Boolean(it.buildRelevant || it.isBuildMatch);
        const buildNote = String(it.buildNote || it.buildReason || "").trim();
        const change7dPct =
          typeof it.change7dPct === "number" && Number.isFinite(it.change7dPct)
            ? it.change7dPct
            : null;
        const volume = Number.isFinite(Number(it.volume)) && Number(it.volume) > 0 ? Math.round(Number(it.volume)) : null;
        const iconUrl = String(it.iconUrl || "").trim();
        const tradeUrl = String(it.tradeUrl || buildFallbackTradeUrl(league, name, baseType)).trim();
        const tierLabel = String(it.tierLabel || it.itemTier || "").trim();
        const isBestPick = Boolean(it.isBestPick === true || (explicitBestId && id === explicitBestId));

        return {
          id,
          name,
          baseType,
          category,
          panel,
          panelLabel,
          count,
          tierLabel,
          unitEx: roundN(unitEx, 3),
          unitChaos: roundN(unitChaos, 2),
          unitDiv: roundN(unitDiv, 4),
          totalEx: roundN(totalEx, 2),
          totalChaos: roundN(totalChaos, 2),
          totalDiv: roundN(totalDiv, 4),
          priceLabel,
          totalPriceLabel,
          pillLabel,
          tier,
          confidence: roundN(confidence, 3),
          isBestPick,
          buildRelevant,
          buildNote,
          change7dPct,
          volume,
          iconUrl,
          tradeUrl,
          rectNorm
        };
      });

    items.sort((a, b) => b.totalEx - a.totalEx || a.name.localeCompare(b.name));

    const bestPick = selectBestPick(items);
    if (bestPick) {
      for (const it of items) {
        it.isBestPick = it.id === bestPick.id;
      }
    }

    const totals = computePanelTotals(items, rates.divEx, rates.chaosPerDiv);
    const grouped = groupLensItems(items, rates.divEx, rates.chaosPerDiv);

    return {
      ok: src.ok !== false,
      isDemo: Boolean(src.isDemo),
      league,
      mode: String(src.mode || "auto"),
      detectedMode: String(src.detectedScene || src.detectedMode || src.mode || "stash"),
      imageWidth: imgW,
      imageHeight: imgH,
      divinePrice: rates.divEx,
      chaosPerDiv: rates.chaosPerDiv,
      elapsedMs: Number(src.elapsedMs || 0),
      templateCount: Number(src.templateCount || 0),
      matchedCount: Number(src.matchedCells ?? src.matchedCount ?? items.length),
      totalSlots: Number(src.occupiedCells ?? src.totalSlots ?? items.length),
      warnings: Array.isArray(src.warnings) ? src.warnings.map(String).filter(Boolean) : [],
      items,
      grouped,
      totals,
      bestPick
    };
  }

  function computePanelTotals(items, divEx, chaosPerDiv) {
    const rates = safeRates(divEx, chaosPerDiv);
    const buckets = {
      stash: { id: "stash", label: "Stash", slotCount: 0, itemCount: 0, totalEx: 0, totalChaos: 0, totalDiv: 0, priceLabel: "0 Ex" },
      inventory: { id: "inventory", label: "Inventory", slotCount: 0, itemCount: 0, totalEx: 0, totalChaos: 0, totalDiv: 0, priceLabel: "0 Ex" },
      reward: { id: "reward", label: "Reward", slotCount: 0, itemCount: 0, totalEx: 0, totalChaos: 0, totalDiv: 0, priceLabel: "0 Ex" }
    };
    let grandTotalEx = 0;
    let totalItemCount = 0;
    let buildMatchCount = 0;

    const list = Array.isArray(items) ? items : [];
    for (const it of list) {
      if (!it) continue;
      const pid = normalizePanelId(it.panel || it.panelType || "stash");
      const ex = Number(it.totalEx ?? (Number(it.unitEx || 0) * Math.max(1, Number(it.count || 1))));
      const safeEx = Number.isFinite(ex) && ex > 0 ? ex : 0;
      const qty = Math.max(1, Math.round(Number(it.count || 1) || 1));
      const b = buckets[pid];
      b.slotCount += 1;
      b.itemCount += qty;
      b.totalEx += safeEx;
      grandTotalEx += safeEx;
      totalItemCount += qty;
      if (it.buildRelevant) buildMatchCount += 1;
    }

    const panelOrder = ["stash", "inventory", "reward"];
    const nonZeroPanels = [];
    for (const pid of panelOrder) {
      const b = buckets[pid];
      b.totalEx = roundN(b.totalEx, 2);
      b.totalChaos = roundN(b.totalEx / rates.exPerChaos, 2);
      b.totalDiv = roundN(b.totalEx / rates.divEx, 3);
      b.priceLabel = b.totalEx > 0 ? formatLensPrice(b.totalEx, rates.divEx, rates.chaosPerDiv) : "0 Ex";
      if (b.slotCount > 0 || b.totalEx > 0) nonZeroPanels.push(b);
    }

    grandTotalEx = roundN(grandTotalEx, 2);
    const grandTotalChaos = roundN(grandTotalEx / rates.exPerChaos, 2);
    const grandTotalDiv = roundN(grandTotalEx / rates.divEx, 3);

    return {
      panels: buckets,
      nonZeroPanels,
      stashEx: buckets.stash.totalEx,
      inventoryEx: buckets.inventory.totalEx,
      rewardEx: buckets.reward.totalEx,
      grandTotalEx,
      grandTotalChaos,
      grandTotalDiv,
      grandPriceLabel: grandTotalEx > 0 ? formatLensTotalPrice(grandTotalEx, rates.divEx, rates.chaosPerDiv) : "0 Ex",
      slotCount: list.length,
      totalItemCount,
      buildMatchCount
    };
  }

  function filterLensItems(items, filterMode = "all", searchText = "", ratesHint = {}) {
    if (!Array.isArray(items) || !items.length) return [];
    const rates = safeRates(ratesHint.divEx, ratesHint.chaosPerDiv);
    const mode = String(filterMode || "all").trim().toLowerCase();
    const q = String(searchText || "").trim().toLowerCase();

    return items.filter((it) => {
      if (!it) return false;
      const totalEx = Number(it.totalEx || 0);
      const totalChaos = Number(it.totalChaos) > 0 ? Number(it.totalChaos) : totalEx / rates.exPerChaos;
      const totalDiv = Number(it.totalDiv) > 0 ? Number(it.totalDiv) : totalEx / rates.divEx;

      if (mode === "1ex" && totalEx < 1) return false;
      if (mode === "1chaos" && totalChaos < 1) return false;
      if (mode === "0.1div" && totalDiv < 0.1) return false;
      if (mode === "build" && !it.buildRelevant) return false;

      if (q) {
        const hay = `${it.name || ""} ${it.baseType || ""} ${it.category || ""} ${it.panelLabel || ""} ${it.tierLabel || ""} ${it.buildNote || ""}`.toLowerCase();
        if (!hay.includes(q)) return false;
      }
      return true;
    });
  }

  function groupLensItems(items, divEx, chaosPerDiv) {
    if (!Array.isArray(items) || !items.length) return [];
    const rates = safeRates(divEx, chaosPerDiv);
    const byKey = new Map();

    for (const it of items) {
      if (!it) continue;
      const key = `${String(it.name || "").trim().toLowerCase()}|${String(it.tierLabel || "").trim().toLowerCase()}`;
      const prev = byKey.get(key);
      if (!prev) {
        byKey.set(key, {
          groupKey: key,
          primarySlotId: it.id,
          slotIds: [it.id],
          slotCount: 1,
          name: it.name,
          baseType: it.baseType || "",
          category: it.category || "currency",
          tierLabel: it.tierLabel || "",
          panels: [it.panelLabel || panelLabelFromId(it.panel)],
          count: Math.max(1, Number(it.count || 1)),
          unitEx: Number(it.unitEx || 0),
          totalEx: Number(it.totalEx || 0),
          isBestPick: Boolean(it.isBestPick),
          buildRelevant: Boolean(it.buildRelevant),
          buildNote: it.buildNote || "",
          change7dPct: it.change7dPct ?? null,
          volume: it.volume ?? null,
          confidence: Number(it.confidence || 0),
          iconUrl: it.iconUrl || "",
          tradeUrl: it.tradeUrl || "",
          _maxSlotEx: Number(it.totalEx || 0)
        });
      } else {
        prev.slotIds.push(it.id);
        prev.slotCount += 1;
        prev.count += Math.max(1, Number(it.count || 1));
        prev.totalEx += Number(it.totalEx || 0);
        if (Number(it.totalEx || 0) > prev._maxSlotEx) {
          prev._maxSlotEx = Number(it.totalEx || 0);
          prev.primarySlotId = it.id;
        }
        const pl = it.panelLabel || panelLabelFromId(it.panel);
        if (pl && !prev.panels.includes(pl)) prev.panels.push(pl);
        if (it.isBestPick) prev.isBestPick = true;
        if (it.buildRelevant) {
          prev.buildRelevant = true;
          if (!prev.buildNote && it.buildNote) prev.buildNote = it.buildNote;
        }
        if (Number(it.confidence || 0) > prev.confidence) prev.confidence = Number(it.confidence || 0);
      }
    }

    const out = [];
    for (const g of byKey.values()) {
      g.totalEx = roundN(g.totalEx, 2);
      g.totalChaos = roundN(g.totalEx / rates.exPerChaos, 2);
      g.totalDiv = roundN(g.totalEx / rates.divEx, 4);
      g.priceLabel = formatLensPrice(g.unitEx, rates.divEx, rates.chaosPerDiv);
      g.totalPriceLabel = formatLensPrice(g.totalEx, rates.divEx, rates.chaosPerDiv);
      g.tier = deriveTier(g.totalEx, rates.divEx, rates.chaosPerDiv);
      g.panelLabel = g.panels.join(" + ");
      delete g._maxSlotEx;
      out.push(g);
    }
    out.sort((a, b) => b.totalEx - a.totalEx || a.name.localeCompare(b.name));
    return out;
  }

  function normalizeCheatSheetSearch(mechanics, activeMechId, query) {
    const list = Array.isArray(mechanics) ? mechanics : [];
    const activeMechanic =
      list.find((m) => m && m.id === activeMechId) ||
      list[0] ||
      { id: activeMechId || "currency", label: "Currency", subtitle: "", count: 0, items: [] };
    const q = String(query || "").trim().toLowerCase();
    if (!q) {
      const items = Array.isArray(activeMechanic.items) ? activeMechanic.items : [];
      return {
        isGlobalSearch: false,
        activeMechanic,
        items,
        totalMatches: items.length
      };
    }

    const seen = new Set();
    const matches = [];
    for (const mech of list) {
      if (!mech || !Array.isArray(mech.items)) continue;
      for (const it of mech.items) {
        if (!it || !it.name) continue;
        const nameLower = String(it.name).toLowerCase();
        const baseLower = String(it.baseType || "").toLowerCase();
        const catLower = String(it.category || "").toLowerCase();
        const labelLower = String(mech.label || "").toLowerCase();
        if (
          nameLower.includes(q) ||
          baseLower.includes(q) ||
          catLower.includes(q) ||
          labelLower.includes(q)
        ) {
          if (seen.has(nameLower)) continue;
          seen.add(nameLower);
          const rank = nameLower === q ? 0 : nameLower.startsWith(q) ? 1 : 2;
          matches.push({
            ...it,
            _mechId: mech.id,
            _mechLabel: mech.label,
            _searchRank: rank
          });
        }
      }
    }
    matches.sort(
      (a, b) =>
        a._searchRank - b._searchRank ||
        Number(b.unitEx || 0) - Number(a.unitEx || 0) ||
        String(a.name || "").localeCompare(String(b.name || ""))
    );
    return {
      isGlobalSearch: true,
      activeMechanic,
      items: matches,
      totalMatches: matches.length
    };
  }

  function itemMonogram(name) {
    const parts = String(name || "?")
      .replace(/[^A-Za-z0-9\s]/g, " ")
      .trim()
      .split(/\s+/)
      .filter((w) => w && !["of", "the", "a", "an", "with", "orb"].includes(w.toLowerCase()));
    if (!parts.length) {
      const clean = String(name || "?").replace(/[^A-Za-z0-9]/g, "");
      return (clean.slice(0, 2) || "?").toUpperCase();
    }
    if (parts.length === 1) return parts[0].slice(0, 2).toUpperCase();
    return (parts[0][0] + parts[1][0]).toUpperCase();
  }

  function buildDemoScanSvgDataUrl(demoItems) {
    const W = 1280;
    const H = 720;
    const tierStroke = {
      div: "#e8c98a",
      chaos: "#84bafa",
      ex: "#c8a86b",
      low: "#5d6678"
    };
    const tierFill = {
      div: "#241d11",
      chaos: "#111b2a",
      ex: "#1a1713",
      low: "#12151d"
    };
    const glyphFill = {
      div: "#f2d393",
      chaos: "#84bafa",
      ex: "#c8a86b",
      low: "#7d889c"
    };

    const escSvg = (s) =>
      String(s == null ? "" : s)
        .replace(/&/g, "&amp;")
        .replace(/</g, "&lt;")
        .replace(/>/g, "&gt;")
        .replace(/"/g, "&quot;");

    const slotNodes = demoItems
      .map((it) => {
        const [nx, ny, nw, nh] = it.rectNorm;
        const x = Math.round(nx * W);
        const y = Math.round(ny * H);
        const w = Math.round(nw * W);
        const h = Math.round(nh * H);
        const cx = Math.round(x + w / 2);
        const cy = Math.round(y + h / 2 - 4);
        const r = Math.max(12, Math.round(Math.min(w, h) * 0.27));
        const st = tierStroke[it.tier] || "#c8a86b";
        const fl = tierFill[it.tier] || "#141822";
        const gl = glyphFill[it.tier] || "#c8a86b";
        const mono = escSvg(itemMonogram(it.name));
        const shape =
          it.panel === "reward"
            ? `<polygon points="${cx},${cy - r} ${cx + r},${cy} ${cx},${cy + r} ${cx - r},${cy}" fill="${gl}" fill-opacity="0.22" stroke="${gl}" stroke-width="1.8"/>`
            : `<circle cx="${cx}" cy="${cy}" r="${r}" fill="${gl}" fill-opacity="0.20" stroke="${gl}" stroke-width="1.8"/><circle cx="${cx}" cy="${cy}" r="${Math.round(r * 0.56)}" fill="none" stroke="${gl}" stroke-opacity="0.65" stroke-width="1"/>`;
        return `<g>
          <rect x="${x}" y="${y}" width="${w}" height="${h}" rx="5" fill="${fl}" stroke="${st}" stroke-opacity="0.38" stroke-width="1.2"/>
          ${shape}
          <text x="${cx}" y="${cy + 4}" text-anchor="middle" fill="${gl}" font-family="Inter,Segoe UI,sans-serif" font-size="11" font-weight="700" letter-spacing="0.06em">${mono}</text>
        </g>`;
      })
      .join("");

    const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="${W}" height="${H}" viewBox="0 0 ${W} ${H}">
      <defs>
        <linearGradient id="bgGrad" x1="0" y1="0" x2="1" y2="1">
          <stop offset="0%" stop-color="#0a0c11"/>
          <stop offset="55%" stop-color="#0d1018"/>
          <stop offset="100%" stop-color="#07080c"/>
        </linearGradient>
        <linearGradient id="hdrGrad" x1="0" y1="0" x2="1" y2="0">
          <stop offset="0%" stop-color="#201a11"/>
          <stop offset="100%" stop-color="#131620"/>
        </linearGradient>
      </defs>
      <rect width="${W}" height="${H}" fill="url(#bgGrad)"/>
      <!-- Left Stash Panel -->
      <rect x="30" y="34" width="690" height="652" rx="10" fill="#0d1017" stroke="#c8a86b" stroke-opacity="0.36" stroke-width="1.5"/>
      <rect x="31" y="35" width="688" height="40" rx="9" fill="url(#hdrGrad)"/>
      <text x="48" y="60" fill="#e8c98a" font-family="Cinzel,Georgia,serif" font-size="14" font-weight="700" letter-spacing="0.08em">ENDGAME STASH · CURRENCY &amp; DUMP TAB</text>
      <text x="702" y="60" text-anchor="end" fill="#8b95a8" font-family="JetBrains Mono,Consolas,monospace" font-size="11">12x12 · DEMO SNAPSHOT</text>
      <!-- Top-Right Ritual Favour Panel -->
      <rect x="748" y="34" width="502" height="352" rx="10" fill="#100e16" stroke="#c8a86b" stroke-opacity="0.45" stroke-width="1.5"/>
      <rect x="749" y="35" width="500" height="40" rx="9" fill="url(#hdrGrad)"/>
      <text x="766" y="60" fill="#e8c98a" font-family="Cinzel,Georgia,serif" font-size="14" font-weight="700" letter-spacing="0.08em">RITUAL ALTAR FAVOURS</text>
      <text x="1232" y="60" text-anchor="end" fill="#a8b0bf" font-family="JetBrains Mono,Consolas,monospace" font-size="11">4,280 TRIBUTE</text>
      <!-- Bottom-Right Inventory Panel -->
      <rect x="748" y="408" width="502" height="278" rx="10" fill="#0d1017" stroke="#5b9ee6" stroke-opacity="0.32" stroke-width="1.4"/>
      <rect x="749" y="409" width="500" height="38" rx="9" fill="#111622"/>
      <text x="766" y="433" fill="#c8a86b" font-family="Cinzel,Georgia,serif" font-size="13" font-weight="700" letter-spacing="0.08em">EXILE INVENTORY</text>
      <text x="1232" y="433" text-anchor="end" fill="#70798b" font-family="JetBrains Mono,Consolas,monospace" font-size="11">MAP HAUL</text>
      ${slotNodes}
    </svg>`;

    return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
  }

  function buildDemoScanFixture(divEx, chaosPerDiv, league = "Conquerors of Wraeclast") {
    const rates = safeRates(divEx, chaosPerDiv);
    const D = rates.divEx;
    const C = rates.exPerChaos;
    const W = 1280;
    const H = 720;
    const cellRect = (x, y, w, h) => [
      roundN(x / W, 4),
      roundN(y / H, 4),
      roundN(w / W, 4),
      roundN(h / H, 4)
    ];

    const stashSpecs = [
      { name: "Divine Orb", category: "currency", count: 3, unitEx: D, change7dPct: 1.8, volume: 4200, conf: 0.98 },
      { name: "Perfect Jeweller's Orb", category: "currency", count: 1, unitEx: D * 2.15, change7dPct: 4.5, volume: 640, conf: 0.96, buildRelevant: true, buildNote: "Upgrades primary clear skill to 6-Link in your active build" },
      { name: "Chaos Orb", category: "currency", count: 38, unitEx: C, change7dPct: -1.2, volume: 9800, conf: 0.97 },
      { name: "Exalted Orb", category: "currency", count: 337, unitEx: 1, change7dPct: 0.0, volume: 18500, conf: 0.99 },
      { name: "Orb of Annulment", category: "currency", count: 8, unitEx: C * 1.9, change7dPct: 3.1, volume: 1420, conf: 0.95 },
      { name: "Soul Core of Azcapa", category: "runes", count: 1, unitEx: D * 0.58, change7dPct: 7.4, volume: 310, conf: 0.93 },
      { name: "Liquid Isolation", category: "delirium", count: 2, unitEx: C * 4.8, change7dPct: 5.2, volume: 260, conf: 0.92 },
      { name: "Greater Exalted Orb", category: "currency", count: 5, unitEx: C * 1.35, change7dPct: 2.0, volume: 1120, conf: 0.94 },
      { name: "Vaal Orb", category: "currency", count: 64, unitEx: C * 0.075, change7dPct: -0.8, volume: 7400, conf: 0.96 },
      { name: "Storm Rune", category: "runes", count: 14, unitEx: C * 0.12, change7dPct: 1.1, volume: 2150, conf: 0.91, buildRelevant: true, buildNote: "Matches active Lightning damage scaling" },
      { name: "Artificer's Orb", category: "currency", count: 28, unitEx: 0.35, change7dPct: -2.4, volume: 5300, conf: 0.94 },
      { name: "Regal Orb", category: "currency", count: 19, unitEx: 0.04, change7dPct: -4.1, volume: 8100, conf: 0.90 }
    ];

    const rewardSpecs = [
      { name: "Omen of Whittling", category: "ritual", count: 1, unitEx: D * 4.2, change7dPct: 8.6, volume: 185, conf: 0.96, isBestPick: true, buildRelevant: true, buildNote: "BIS endgame crafting omen — removes lowest-level modifier for Craft Studio target" },
      { name: "Audience with the King", category: "ritual", count: 1, unitEx: D * 1.45, change7dPct: 3.9, volume: 410, conf: 0.95 },
      { name: "Omen of Dextral Erasure", category: "ritual", count: 1, unitEx: D * 0.85, change7dPct: -1.7, volume: 220, conf: 0.93 },
      { name: "Greater Essence of Electricity", category: "essences", count: 2, unitEx: C * 6.4, change7dPct: 4.1, volume: 390, conf: 0.92, buildRelevant: true, buildNote: "High-value crafting essence for Lightning weapon bases" }
    ];

    const invSpecs = [
      { name: "Fracturing Orb", category: "currency", count: 1, unitEx: D * 1.75, change7dPct: 5.8, volume: 320, conf: 0.95 },
      { name: "Omen of Corruption", category: "ritual", count: 2, unitEx: C * 2.8, change7dPct: 1.4, volume: 680, conf: 0.93 },
      { name: "Breach Splinter", category: "breach", count: 85, unitEx: C * 0.06, change7dPct: 2.3, volume: 6200, conf: 0.92 },
      { name: "Orb of Alchemy", category: "currency", count: 15, unitEx: 0.22, change7dPct: -0.5, volume: 9100, conf: 0.91 }
    ];

    const rawItems = [];
    // Lay out Stash 4x3 grid inside x=54..696, y=98..660
    stashSpecs.forEach((sp, i) => {
      const col = i % 4;
      const row = Math.floor(i / 4);
      const x = 56 + col * 162;
      const y = 98 + row * 190;
      rawItems.push({
        id: `demo-stash-${i}`,
        name: sp.name,
        category: sp.category,
        panel: "stash",
        panelLabel: "Stash",
        count: sp.count,
        unitEx: sp.unitEx,
        totalEx: sp.unitEx * sp.count,
        confidence: sp.conf,
        change7dPct: sp.change7dPct,
        volume: sp.volume,
        buildRelevant: Boolean(sp.buildRelevant),
        buildNote: sp.buildNote || "",
        rectNorm: cellRect(x, y, 146, 172)
      });
    });

    // Lay out Ritual Rewards 2x2 grid inside x=772..1226, y=96..364
    rewardSpecs.forEach((sp, i) => {
      const col = i % 2;
      const row = Math.floor(i / 2);
      const x = 772 + col * 234;
      const y = 94 + row * 140;
      rawItems.push({
        id: `demo-reward-${i}`,
        name: sp.name,
        category: sp.category,
        panel: "reward",
        panelLabel: "Ritual",
        count: sp.count,
        unitEx: sp.unitEx,
        totalEx: sp.unitEx * sp.count,
        confidence: sp.conf,
        change7dPct: sp.change7dPct,
        volume: sp.volume,
        isBestPick: Boolean(sp.isBestPick),
        buildRelevant: Boolean(sp.buildRelevant),
        buildNote: sp.buildNote || "",
        rectNorm: cellRect(x, y, 218, 126)
      });
    });

    // Lay out Inventory 4x1 row inside x=772..1226, y=468..662
    invSpecs.forEach((sp, i) => {
      const x = 772 + i * 116;
      const y = 468;
      rawItems.push({
        id: `demo-inv-${i}`,
        name: sp.name,
        category: sp.category,
        panel: "inventory",
        panelLabel: "Inventory",
        count: sp.count,
        unitEx: sp.unitEx,
        totalEx: sp.unitEx * sp.count,
        confidence: sp.conf,
        change7dPct: sp.change7dPct,
        volume: sp.volume,
        buildRelevant: Boolean(sp.buildRelevant),
        buildNote: sp.buildNote || "",
        rectNorm: cellRect(x, y, 106, 188)
      });
    });

    const scan = normalizeScanPayload(
      {
        ok: true,
        isDemo: true,
        league,
        mode: "auto",
        detectedMode: "stash+ritual+inventory",
        imageWidth: W,
        imageHeight: H,
        divinePrice: rates.divEx,
        chaosPerDiv: rates.chaosPerDiv,
        elapsedMs: 94,
        templateCount: 1050,
        matchedCount: rawItems.length,
        totalSlots: rawItems.length,
        items: rawItems
      },
      rates
    );

    const imgDataUrl = buildDemoScanSvgDataUrl(scan.items);
    return { scan, imgDataUrl };
  }

  const OmenLensHelpers = {
    MAX_IMAGE_BYTES,
    ALLOWED_IMAGE_MIMES,
    LENS_MODES,
    VALUE_FILTERS,
    DEFAULT_MECHANIC_DEFS,
    convertCurrencyAmount,
    formatLensPrice,
    formatLensTotalPrice,
    formatShortPillPrice,
    formatCompactNum,
    filterLensItems,
    computePanelTotals,
    validateImageFile,
    selectBestPick,
    groupLensItems,
    normalizeScanPayload,
    normalizeCheatSheetSearch,
    buildFallbackTradeUrl,
    itemMonogram,
    buildDemoScanFixture
  };

  // ==========================================================================
  // INTERACTIVE LENS CONTROLLER MODULE (window.OmenModules.createToolsLens)
  // ==========================================================================

  function createToolsLens(ctx) {
    let isActive = false;
    let activeSubView = "scanner"; // "scanner" | "cheatsheet"
    let selectedMode = "auto";     // "auto" | "stash" | "inventory" | "reward" | "quad"

    // Template DB status
    let dbStatus = {
      ready: false,
      syncing: false,
      syncDone: 0,
      syncTotal: 0,
      templateCount: 0,
      catalogCount: 0,
      lastSyncedAt: null,
      league: "",
      divinePrice: 0,
      chaosPerDiv: 20,
      error: ""
    };

    // Active Scan state
    let scanBusy = false;
    let scanError = "";
    let activeImageUrl = "";
    let lastImageBase64 = "";
    let activeScan = null;
    let selectedSlotId = "";
    let filterMode = "all";
    let showPills = true;
    let breakdownView = "grouped"; // "grouped" | "slots"
    let breakdownSearch = "";
    let loggingRoi = false;

    // Exchange & Mechanic Cheat-Sheet state
    let cheatSheetData = null;
    let cheatSheetFetchedAt = 0;
    let cheatSheetLoading = false;
    let cheatSheetError = "";
    let activeMechId = "currency";
    let mechSearch = "";
    let convAmount = "1";
    let convUnit = "div"; // "div" | "chaos" | "ex"

    function getLiveRates() {
      const divEx = Number(
        (cheatSheetData && cheatSheetData.divinePrice) ||
        (activeScan && activeScan.divinePrice) ||
        dbStatus.divinePrice ||
        ctx.liveDivinePrice ||
        300
      );
      const chaosPerDiv = Number(
        (cheatSheetData && cheatSheetData.chaosPerDiv) ||
        (activeScan && activeScan.chaosPerDiv) ||
        dbStatus.chaosPerDiv ||
        20
      );
      return safeRates(divEx, chaosPerDiv);
    }

    function getActiveLeague() {
      return String(
        (cheatSheetData && cheatSheetData.league) ||
        (activeScan && activeScan.league) ||
        dbStatus.league ||
        "Standard"
      );
    }

    function resolveProxyIconUrl(rawUrl) {
      const u = String(rawUrl || "").trim();
      if (!u) return "";
      if (u.startsWith("data:image/")) return u;
      if ((u.startsWith("https://") || u.startsWith("http://")) && ctx.isLocalBridge) {
        const base = ctx.API_BASE || "";
        return `${base}/api/art/proxy?url=${encodeURIComponent(u)}`;
      }
      return "";
    }

    function renderIconBadgeHtml(iconUrl, name, sizeCls = "lens-ico-sm") {
      const resolved = resolveProxyIconUrl(iconUrl);
      const mono = ctx.escHtml(itemMonogram(name));
      if (!resolved) {
        return `<span class="lens-ico-fallback ${sizeCls}" aria-hidden="true">${mono}</span>`;
      }
      return `<img class="lens-ico-img ${sizeCls}" src="${ctx.escHtml(resolved)}" alt="" loading="lazy" draggable="false" onerror="this.style.display='none';if(this.nextElementSibling)this.nextElementSibling.style.display='inline-flex';" /><span class="lens-ico-fallback ${sizeCls}" style="display:none;" aria-hidden="true">${mono}</span>`;
    }

    function stripBase64Prefix(dataUrl) {
      const s = String(dataUrl || "");
      const idx = s.indexOf(",");
      return idx >= 0 ? s.slice(idx + 1) : s;
    }

    function readBlobAsDataUrl(blob) {
      return new Promise((resolve, reject) => {
        if (!blob) {
          reject(new Error("Empty image blob"));
          return;
        }
        if (typeof blob._mockDataUrl === "string") {
          resolve(blob._mockDataUrl);
          return;
        }
        if (typeof FileReader !== "undefined") {
          const reader = new FileReader();
          reader.onload = () => resolve(String(reader.result || ""));
          reader.onerror = () => reject(new Error("Could not read screenshot image."));
          reader.readAsDataURL(blob);
          return;
        }
        if (typeof blob.arrayBuffer === "function") {
          blob.arrayBuffer().then((buf) => {
            const bytes = new Uint8Array(buf);
            let bin = "";
            for (let i = 0; i < bytes.length; i++) bin += String.fromCharCode(bytes[i]);
            const b64 = typeof btoa === "function" ? btoa(bin) : Buffer.from(bytes).toString("base64");
            resolve(`data:${blob.type || "image/png"};base64,${b64}`);
          }, reject);
          return;
        }
        reject(new Error("FileReader unavailable in this environment."));
      });
    }

    // ------------------------------------------------------------------------
    // Backend API Calls
    // ------------------------------------------------------------------------

    async function fetchStatus() {
      if (!ctx.isLocalBridge) {
        render();
        return dbStatus;
      }
      try {
        const resp = await ctx.apiFetch("/api/lens/status", { cache: "no-store" });
        const d = await resp.json().catch(() => null);
        if (d && d.ok !== false) {
          const tpl = Number(d.templateCount ?? d.cachedCount ?? d.loadedTemplates ?? d.count ?? 0);
          const cat = Number(d.catalogCount ?? d.totalCatalog ?? d.iconCatalogCount ?? tpl);
          dbStatus = {
            ready: Boolean(d.ready ?? tpl > 0),
            syncing: Boolean(d.syncing || d.inProgress),
            syncDone: Number(d.syncDone ?? 0),
            syncTotal: Number(d.syncTotal ?? cat ?? 0),
            templateCount: tpl,
            catalogCount: cat,
            lastSyncedAt: d.lastSyncedAt || d.updatedAt || null,
            league: String(d.league || dbStatus.league || ""),
            divinePrice: Number(d.divinePrice || dbStatus.divinePrice || 0),
            chaosPerDiv: Number(d.chaosPerDiv || dbStatus.chaosPerDiv || 20),
            error: String(d.lastError || d.error || "")
          };
          if (dbStatus.divinePrice > 0) ctx.liveDivinePrice = dbStatus.divinePrice;
        }
      } catch (_) {}
      render();
      return dbStatus;
    }

    async function syncTemplates() {
      if (!ctx.isLocalBridge) {
        ctx.showToast("Local Omen bridge offline — start Omen desktop app to sync icon templates.");
        return null;
      }
      if (dbStatus.syncing) return dbStatus;
      dbStatus.syncing = true;
      dbStatus.error = "";
      render();
      try {
        const resp = await ctx.apiFetch("/api/lens/sync-templates", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({})
        });
        const d = await resp.json().catch(() => null);
        if (d && d.ok !== false) {
          const tpl = Number(d.templateCount ?? d.synced ?? d.cachedCount ?? d.loadedTemplates ?? dbStatus.templateCount ?? 0);
          const cat = Number(d.catalogCount ?? d.totalCatalog ?? tpl);
          dbStatus = {
            ...dbStatus,
            ready: tpl > 0,
            syncing: false,
            templateCount: tpl,
            catalogCount: cat,
            lastSyncedAt: d.lastSyncedAt || new Date().toISOString(),
            error: ""
          };
          ctx.showToast(`Lens icon database ready (${tpl.toLocaleString("en-US")} templates synced)`);
          return d;
        }
        dbStatus.syncing = false;
        dbStatus.error = (d && (d.lastError || d.error)) || "Icon template sync failed.";
        ctx.showToast(dbStatus.error);
        return d;
      } catch (e) {
        dbStatus.syncing = false;
        dbStatus.error = `Template sync failed (${e && e.message ? e.message : "offline"}).`;
        ctx.showToast(dbStatus.error);
        return null;
      } finally {
        render();
      }
    }

    async function scanImageBase64(imageBase64, imgDataUrl, modeOverride) {
      const mode = modeOverride || selectedMode || "auto";
      const cleanB64 = stripBase64Prefix(imageBase64);
      if (!cleanB64) {
        scanError = "Could not encode screenshot data.";
        render();
        return null;
      }
      activeImageUrl = imgDataUrl || activeImageUrl;
      lastImageBase64 = cleanB64;
      scanBusy = true;
      scanError = "";
      render();

      if (!ctx.isLocalBridge) {
        scanBusy = false;
        scanError = "Local Omen bridge offline — start the desktop app to scan live screenshots, or click Load Demo.";
        render();
        return null;
      }

      try {
        const resp = await ctx.apiFetch("/api/lens/scan", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ imageBase64: cleanB64, mode })
        });
        const d = await resp.json().catch(() => null);
        if (!resp.ok || !d || d.ok === false) {
          scanError = (d && d.error) || `Scan failed (HTTP ${resp.status}). Ensure a clear PoE 2 Stash, Inventory, or Ritual window is visible.`;
          activeScan = null;
          return null;
        }
        applyScanResult(d, activeImageUrl);
        if (activeScan && activeScan.templateCount > 0) {
          dbStatus.templateCount = Math.max(dbStatus.templateCount, activeScan.templateCount);
          dbStatus.ready = true;
        }
        if (activeScan && !activeScan.items.length) {
          ctx.showToast("Screenshot scanned — no valued PoE 2 items detected. Try switching the scan mode.");
        } else if (activeScan) {
          ctx.showToast(`Matched ${activeScan.items.length} items · Total ${activeScan.totals.grandPriceLabel}`);
        }
        return activeScan;
      } catch (e) {
        scanError = `Screenshot scan error (${e && e.message ? e.message : "offline"}).`;
        return null;
      } finally {
        scanBusy = false;
        render();
      }
    }

    async function handleImageFile(file) {
      const check = validateImageFile(file);
      if (!check.ok) {
        scanError = check.error;
        ctx.showToast(check.error);
        render();
        return null;
      }
      try {
        const dataUrl = await readBlobAsDataUrl(file);
        return await scanImageBase64(dataUrl, dataUrl, selectedMode);
      } catch (e) {
        scanError = `Could not read screenshot (${e && e.message ? e.message : "invalid file"}).`;
        render();
        return null;
      }
    }

    function applyScanResult(result, imgDataUrl) {
      const rates = getLiveRates();
      const norm = normalizeScanPayload(result, {
        divEx: rates.divEx,
        chaosPerDiv: rates.chaosPerDiv,
        league: getActiveLeague()
      });
      activeScan = norm;
      if (imgDataUrl) activeImageUrl = imgDataUrl;
      scanError = "";
      selectedSlotId = norm.bestPick ? norm.bestPick.id : (norm.items[0] ? norm.items[0].id : "");
      if (norm.divinePrice > 0) ctx.liveDivinePrice = norm.divinePrice;
      render();
      return norm;
    }

    function loadDemoScan() {
      const rates = getLiveRates();
      const demo = buildDemoScanFixture(rates.divEx, rates.chaosPerDiv, getActiveLeague());
      lastImageBase64 = "";
      activeImageUrl = demo.imgDataUrl;
      activeScan = demo.scan;
      scanError = "";
      scanBusy = false;
      filterMode = "all";
      breakdownSearch = "";
      selectedSlotId = demo.scan.bestPick ? demo.scan.bestPick.id : (demo.scan.items[0] ? demo.scan.items[0].id : "");
      activeSubView = "scanner";
      render();
      return demo.scan;
    }

    function clearScan() {
      activeScan = null;
      activeImageUrl = "";
      lastImageBase64 = "";
      selectedSlotId = "";
      scanError = "";
      scanBusy = false;
      breakdownSearch = "";
      filterMode = "all";
      render();
    }

    async function logItemsToRoi(itemsToLog, panelLabel) {
      const list = Array.isArray(itemsToLog) ? itemsToLog.filter(Boolean) : [];
      if (!list.length) {
        ctx.showToast("No matched items to log.");
        return null;
      }
      if (!ctx.isLocalBridge) {
        ctx.showToast("Local Omen bridge offline — start Omen desktop app to log to ROI Ledger.");
        return null;
      }
      if (loggingRoi) return null;
      loggingRoi = true;
      render();
      try {
        const payload = {
          items: list.map((it) => ({
            name: String(it.name || ""),
            count: Math.max(1, Math.round(Number(it.count || 1) || 1)),
            totalEx: roundN(Number(it.totalEx || 0), 2),
            category: String(it.category || "currency")
          })),
          panelLabel: String(panelLabel || "Stash Lens")
        };
        const resp = await ctx.apiFetch("/api/lens/log-to-roi", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify(payload)
        });
        const d = await resp.json().catch(() => null);
        if (resp.ok && d && d.ok !== false) {
          const logged = Number(d.loggedCount ?? payload.items.length);
          const sumEx = Number(
            d.loggedEx ?? d.totalEx ?? payload.items.reduce((acc, x) => acc + Number(x.totalEx || 0), 0)
          );
          const rates = getLiveRates();
          ctx.showToast(
            `Logged ${logged} item${logged === 1 ? "" : "s"} to ROI Ledger (+${formatLensPrice(sumEx, rates.divEx, rates.chaosPerDiv)})`
          );
          if (ctx.roiMod && typeof ctx.roiMod.fetchRoiSession === "function") {
            ctx.roiMod.fetchRoiSession();
          }
          return d;
        }
        ctx.showToast((d && d.error) || "Could not log items to ROI Ledger.");
        return d;
      } catch (e) {
        ctx.showToast(`ROI logging failed (${e && e.message ? e.message : "offline"}).`);
        return null;
      } finally {
        loggingRoi = false;
        render();
      }
    }

    async function fetchCheatSheet(force = false) {
      if (!ctx.isLocalBridge) {
        cheatSheetLoading = false;
        cheatSheetError = "Local Omen bridge offline — start desktop app for live PoE 2 exchange & mechanic cheat-sheets.";
        render();
        return null;
      }
      if (!force && cheatSheetData && Date.now() - cheatSheetFetchedAt < 120000) {
        cheatSheetError = "";
        render();
        return cheatSheetData;
      }
      cheatSheetLoading = true;
      cheatSheetError = "";
      render();
      try {
        const resp = await ctx.apiFetch(`/api/economy/cheatsheet?force=${force ? "1" : "0"}`, {
          cache: "no-store"
        });
        const d = await resp.json().catch(() => null);
        if (resp.ok && d && d.ok !== false) {
          cheatSheetData = d;
          cheatSheetFetchedAt = d.stale ? Date.now() - 105000 : Date.now();
          cheatSheetError = "";
          if (Number(d.divinePrice) > 0) ctx.liveDivinePrice = Number(d.divinePrice);
          if (Number(d.chaosPerDiv) > 0) dbStatus.chaosPerDiv = Number(d.chaosPerDiv);
          if (d.league) dbStatus.league = String(d.league);
          return d;
        }
        cheatSheetError = (d && d.error) || "Live exchange & mechanic cheat-sheets temporarily unavailable.";
        return null;
      } catch (e) {
        cheatSheetError = `Could not reach live cheat-sheet service (${e && e.message ? e.message : "offline"}).`;
        return null;
      } finally {
        cheatSheetLoading = false;
        render();
      }
    }

    // ------------------------------------------------------------------------
    // Manual Clipboard Paste Handler (Active ONLY when Stash Lens tab is open!)
    // ------------------------------------------------------------------------

    function handleGlobalPaste(ev) {
      if (!isActive || activeSubView !== "scanner") return;
      const tag = ev && ev.target && ev.target.tagName ? String(ev.target.tagName).toUpperCase() : "";
      if (tag === "INPUT" || tag === "TEXTAREA" || (ev.target && ev.target.isContentEditable)) return;
      const cd = ev && ev.clipboardData;
      if (!cd) return;

      const items = cd.items || [];
      for (let i = 0; i < items.length; i++) {
        const it = items[i];
        if (it && it.type && String(it.type).toLowerCase().startsWith("image/")) {
          const blob = typeof it.getAsFile === "function" ? it.getAsFile() : null;
          if (blob) {
            if (typeof ev.preventDefault === "function") ev.preventDefault();
            handleImageFile(blob);
            return;
          }
        }
      }
      const files = cd.files || [];
      for (let i = 0; i < files.length; i++) {
        const f = files[i];
        if (f && (!f.type || String(f.type).toLowerCase().startsWith("image/"))) {
          if (typeof ev.preventDefault === "function") ev.preventDefault();
          handleImageFile(f);
          return;
        }
      }
    }

    async function readClipboardImageManual() {
      if (typeof navigator === "undefined" || !navigator.clipboard || typeof navigator.clipboard.read !== "function") {
        ctx.showToast("Press Ctrl+V directly while Stash Lens is open to paste your screenshot.");
        return;
      }
      try {
        const clipItems = await navigator.clipboard.read();
        for (const item of clipItems) {
          const imgType = (item.types || []).find((tp) => String(tp).toLowerCase().startsWith("image/"));
          if (imgType) {
            const blob = await item.getType(imgType);
            await handleImageFile(blob);
            return;
          }
        }
        ctx.showToast("No image found on clipboard — press Win+Shift+S in PoE 2 first.");
      } catch (_) {
        ctx.showToast("Clipboard read blocked — press Ctrl+V directly inside Stash Lens instead.");
      }
    }

    // ------------------------------------------------------------------------
    // Rendering Helpers (Sub-View 1: Screenshot Lens)
    // ------------------------------------------------------------------------

    function getSelectedItem() {
      if (!activeScan || !activeScan.items.length) return null;
      return (
        activeScan.items.find((it) => it.id === selectedSlotId) ||
        activeScan.bestPick ||
        activeScan.items[0] ||
        null
      );
    }

    function getFilteredItems() {
      if (!activeScan) return [];
      return filterLensItems(activeScan.items, filterMode, breakdownSearch, {
        divEx: activeScan.divinePrice,
        chaosPerDiv: activeScan.chaosPerDiv
      });
    }

    function renderDbStatusPillHtml() {
      const tpl = dbStatus.templateCount || (activeScan ? activeScan.templateCount : 0);
      if (dbStatus.syncing) {
        const prog = dbStatus.syncTotal > 0 ? ` ${dbStatus.syncDone}/${dbStatus.syncTotal}` : "";
        return `<span class="lens-db-pill is-syncing"><span class="lens-db-dot"></span>Syncing${prog}...</span>`;
      }
      if (tpl > 0) {
        return `<span class="lens-db-pill is-ready" title="Cached PoE 2 item icon templates ready for instant offline matching"><span class="lens-db-dot"></span>${tpl.toLocaleString("en-US")} Icons Ready</span>`;
      }
      return `<span class="lens-db-pill is-idle" title="Click Sync Icons to build local PoE 2 template cache"><span class="lens-db-dot"></span>Templates Not Synced</span>`;
    }

    function renderOverlayPillsHtml(filteredItems) {
      if (!showPills || !activeScan) return "";
      return filteredItems
        .filter((it) => Array.isArray(it.rectNorm) && it.rectNorm.length >= 4)
        .map((it) => {
          const [nx, ny, nw, nh] = it.rectNorm;
          const isSel = it.id === selectedSlotId;
          const cls = [
            "lens-slot-box",
            `tier-${it.tier}`,
            isSel ? "is-selected" : "",
            it.isBestPick ? "is-best" : "",
            it.buildRelevant ? "is-build" : ""
          ]
            .filter(Boolean)
            .join(" ");
          const style = `left:${(nx * 100).toFixed(3)}%;top:${(ny * 100).toFixed(3)}%;width:${(nw * 100).toFixed(3)}%;height:${(nh * 100).toFixed(3)}%;`;
          const tooltip = `${it.name}${it.count > 1 ? ` (x${it.count})` : ""} - ${it.totalPriceLabel}`;
          const displayPill = (nw < 0.085 && it.pillLabel) ? it.pillLabel : it.totalPriceLabel;
          return `<button type="button" class="${cls}" style="${style}" data-slot-id="${ctx.escHtml(it.id)}" title="${ctx.escHtml(tooltip)}" aria-label="${ctx.escHtml(tooltip)}">
            ${it.isBestPick ? `<span class="lens-tag-best">BEST</span>` : ""}
            ${it.buildRelevant ? `<span class="lens-tag-build">BUILD</span>` : ""}
            ${it.count > 1 ? `<span class="lens-tag-stack num">x${it.count}</span>` : ""}
            <span class="lens-price-pill num">${ctx.escHtml(displayPill)}</span>
          </button>`;
        })
        .join("");
    }

    function renderInspectorCardHtml(item) {
      if (!item) {
        return `<div class="lens-inspector-card lens-inspector-empty">
          <div class="dim" style="font-size:11.5px;">Click any highlighted slot or list row to inspect prices, 7d trend, and Trade 2 link.</div>
        </div>`;
      }
      const chg = item.change7dPct;
      const isUp = chg == null ? true : chg >= 0;
      const chgHtml =
        chg != null
          ? `<span class="${isUp ? "econ-delta-pos" : "econ-delta-neg"}">${chg >= 0 ? "+" : ""}${chg.toFixed(1)}%</span>`
          : `<span class="dim">--</span>`;
      const confPct = Math.round(Number(item.confidence || 0) * 100);
      const subTotalDetail =
        item.totalDiv >= 1
          ? `${formatCompactNum(item.totalChaos, 1)} C · ${Math.round(item.totalEx)} Ex`
          : item.totalChaos >= 1
            ? `${formatCompactNum(item.totalDiv, 2)} Div · ${Math.round(item.totalEx)} Ex`
            : `${formatCompactNum(item.totalChaos, 2)} C`;

      return `<div class="lens-inspector-card tier-${ctx.escHtml(item.tier)}">
        <div class="lens-insp-head">
          <div class="lens-insp-ico-frame">${renderIconBadgeHtml(item.iconUrl, item.name, "lens-ico-lg")}</div>
          <div class="lens-insp-title-col">
            <div class="lens-insp-name-row">
              <strong class="lens-insp-name">${ctx.escHtml(item.name)}</strong>
              ${item.count > 1 ? `<span class="pill pill-xs num">x${item.count}</span>` : ""}
              ${item.isBestPick ? `<span class="lens-badge-best">BEST</span>` : ""}
            </div>
            <div class="lens-insp-meta-row">
              <span class="pill pill-xs">${ctx.escHtml(item.panelLabel)}</span>
              ${item.tierLabel ? `<span class="pill pill-amber pill-xs">${ctx.escHtml(item.tierLabel)}</span>` : ""}
              ${item.baseType ? `<span class="dim">${ctx.escHtml(item.baseType)}</span>` : `<span class="dim">${ctx.escHtml(item.category)}</span>`}
            </div>
          </div>
        </div>

        <div class="lens-insp-metrics num">
          <div class="lens-metric-cell">
            <span class="lens-metric-lbl">Unit Price</span>
            <strong class="lens-metric-val">${ctx.escHtml(item.priceLabel)}</strong>
            <span class="lens-metric-sub">${formatCompactNum(item.unitEx, 1)} Ex</span>
          </div>
          <div class="lens-metric-cell is-primary">
            <span class="lens-metric-lbl">Stack Total</span>
            <strong class="lens-metric-val is-gold">${ctx.escHtml(item.totalPriceLabel)}</strong>
            <span class="lens-metric-sub">${ctx.escHtml(subTotalDetail)}</span>
          </div>
          <div class="lens-metric-cell">
            <span class="lens-metric-lbl">7d / Match</span>
            <strong class="lens-metric-val">${chgHtml}</strong>
            <span class="lens-metric-sub">${item.volume ? `Vol ${item.volume}` : ""}${item.volume && confPct ? " · " : ""}${confPct ? `${confPct}%` : ""}</span>
          </div>
        </div>

        ${
          item.buildRelevant
            ? `<div class="lens-build-callout">${ctx.ico("shieldCheck")} <span><b>BUILD MATCH:</b> ${ctx.escHtml(item.buildNote || "Relevant to your active PoB2 character build.")}</span></div>`
            : ""
        }

        <div class="lens-insp-actions">
          <button id="lensInspTradeBtn" type="button" class="btn btn-sm btn-brass" data-url="${ctx.escHtml(item.tradeUrl)}">${ctx.ico("trade")} Open Trade 2</button>
          <button id="lensInspCopyBtn" type="button" class="btn btn-sm btn-ghost" data-copy="${ctx.escHtml(item.name)}">Copy Name</button>
          <button id="lensInspRoiBtn" type="button" class="btn btn-sm btn-ghost" ${loggingRoi ? "disabled" : ""}>Log to ROI</button>
        </div>
      </div>`;
    }

    function renderBreakdownRowsHtml(filteredItems) {
      if (!filteredItems.length) {
        return `<div class="lens-breakdown-empty dim">No items match the current value or search filter.</div>`;
      }
      const rates = getLiveRates();
      if (breakdownView === "grouped") {
        const grouped = groupLensItems(filteredItems, rates.divEx, rates.chaosPerDiv);
        return grouped
          .map((g) => {
            const isSel = g.slotIds.includes(selectedSlotId);
            const slotAttr = g.slotIds.join(" ");
            return `<button type="button" class="lens-item-row tier-${ctx.escHtml(g.tier)} ${isSel ? "is-selected" : ""}" data-select-slot="${ctx.escHtml(g.primarySlotId)}" data-slot-ids="${ctx.escHtml(slotAttr)}">
              <div class="lens-row-left">
                ${renderIconBadgeHtml(g.iconUrl, g.name, "lens-ico-sm")}
                <div class="lens-row-text">
                  <div class="lens-row-name-line">
                    <span class="lens-row-name">${ctx.escHtml(g.name)}</span>
                    ${g.count > 1 ? `<span class="lens-row-qty num">x${g.count}</span>` : ""}
                    ${g.isBestPick ? `<span class="lens-micro-best">BEST</span>` : ""}
                    ${g.buildRelevant ? `<span class="lens-micro-build">BUILD</span>` : ""}
                  </div>
                  <div class="lens-row-sub dim">${ctx.escHtml(g.panelLabel)}${g.slotCount > 1 ? ` · ${g.slotCount} slots` : ""} · ${ctx.escHtml(g.priceLabel)} ea</div>
                </div>
              </div>
              <div class="lens-row-right num">
                <div class="lens-row-price">${ctx.escHtml(g.totalPriceLabel)}</div>
                <div class="lens-row-sub dim">${formatCompactNum(g.totalEx, 1)} Ex</div>
              </div>
            </button>`;
          })
          .join("");
      }

      return filteredItems
        .map((it) => {
          const isSel = it.id === selectedSlotId;
          return `<button type="button" class="lens-item-row tier-${ctx.escHtml(it.tier)} ${isSel ? "is-selected" : ""}" data-select-slot="${ctx.escHtml(it.id)}" data-slot-ids="${ctx.escHtml(it.id)}">
            <div class="lens-row-left">
              ${renderIconBadgeHtml(it.iconUrl, it.name, "lens-ico-sm")}
              <div class="lens-row-text">
                <div class="lens-row-name-line">
                  <span class="lens-row-name">${ctx.escHtml(it.name)}</span>
                  ${it.count > 1 ? `<span class="lens-row-qty num">x${it.count}</span>` : ""}
                  ${it.isBestPick ? `<span class="lens-micro-best">BEST</span>` : ""}
                  ${it.buildRelevant ? `<span class="lens-micro-build">BUILD</span>` : ""}
                </div>
                <div class="lens-row-sub dim">${ctx.escHtml(it.panelLabel)}${it.confidence ? ` · ${Math.round(it.confidence * 100)}%` : ""}</div>
              </div>
            </div>
            <div class="lens-row-right num">
              <div class="lens-row-price">${ctx.escHtml(it.totalPriceLabel)}</div>
              <div class="lens-row-sub dim">${formatCompactNum(it.totalEx, 1)} Ex</div>
            </div>
          </button>`;
        })
        .join("");
    }

    function renderScannerSubViewHtml() {
      const modeButtons = LENS_MODES.map(
        (m) =>
          `<button type="button" class="seg-btn ${selectedMode === m.id ? "active" : ""}" data-lens-mode="${m.id}">${ctx.escHtml(m.label)}</button>`
      ).join("");

      const hasImage = Boolean(activeScan || activeImageUrl);
      const toolbarHtml = `<div class="lens-toolbar">
        <div class="seg-group lens-mode-group" role="tablist" aria-label="Screenshot Scan Mode">${modeButtons}</div>
        <div class="lens-toolbar-actions">
          <input id="lensFileInput" type="file" accept="image/png,image/jpeg,image/webp" style="display:none;" />
          <button id="lensUploadBtn" type="button" class="btn btn-sm btn-brass">${ctx.ico("camera")} Upload Screenshot</button>
          <button id="lensPasteBtn" type="button" class="btn btn-sm btn-ghost" title="Read screenshot directly from clipboard (or press Ctrl+V)">Paste</button>
          <button id="lensDemoBtn" type="button" class="btn btn-sm btn-ghost" title="Load interactive demo Stash + Ritual Favour scan">Load Demo</button>
          ${hasImage ? `<button id="lensClearBtn" type="button" class="btn btn-sm btn-ghost">Clear</button>` : ""}
        </div>
      </div>`;

      const statusBannerHtml = scanBusy
        ? `<div class="lens-scan-progress"><span class="lens-spinner" aria-hidden="true"></span><span>Scanning screenshot against ${(dbStatus.templateCount || 1050).toLocaleString("en-US")} PoE 2 item templates...</span></div>`
        : scanError
          ? `<div class="omen-inline-err"><span>${ctx.ico("warn")} ${ctx.escHtml(scanError)}</span><button id="lensDismissErrBtn" type="button" class="btn btn-sm btn-ghost">Dismiss</button></div>`
          : "";

      if (!hasImage) {
        return `${toolbarHtml}${statusBannerHtml}
          <div id="lensDropzone" class="lens-dropzone" tabindex="0" role="region" aria-label="Screenshot drop and paste area">
            <div class="lens-drop-emblem">${ctx.ico("camera")}</div>
            <div class="lens-drop-title">Paste a PoE 2 Screenshot (<kbd class="kbd-key">Ctrl+V</kbd>) or Drop Image Here</div>
            <div class="lens-drop-sub">Press <kbd class="kbd-key">Win+Shift+S</kbd> in Path of Exile 2, then press <kbd class="kbd-key">Ctrl+V</kbd> here · PNG, JPG, WebP up to 20 MB · 100% Manual &amp; GGG ToS Safe</div>
            <div class="lens-drop-cta-row">
              <button id="lensDropUploadBtn" type="button" class="btn btn-brass">${ctx.ico("camera")} Upload Screenshot</button>
              <button id="lensDropDemoBtn" type="button" class="btn btn-ghost lens-demo-outline">${ctx.ico("spark")} Load Sample Scan</button>
            </div>
          </div>
          <div class="lens-guide-grid">
            <div class="lens-guide-card">
              <div class="lens-guide-kicker">01 · Capture Any Panel</div>
              <div class="lens-guide-body">Supports Regular 12x12 &amp; Quad 24x24 Stash, Currency/Essence/Gem tabs, Inventory 12x5, Ritual Favours, and Expedition windows.</div>
            </div>
            <div class="lens-guide-card">
              <div class="lens-guide-kicker">02 · Live Stack &amp; Build Value</div>
              <div class="lens-guide-body">Reads stack counts, Tier II/III badges, multi-cell Uniques, and flags emerald <b>BUILD</b> matches tied to your active PoB2 character.</div>
            </div>
            <div class="lens-guide-card">
              <div class="lens-guide-kicker">03 · Inspect &amp; Log Profit</div>
              <div class="lens-guide-body">Click any glowing price pill to inspect 7d market trends, open Trade 2, or log the full haul into Omen's ROI Ledger in 1 click.</div>
            </div>
          </div>`;
      }

      const totals = activeScan ? activeScan.totals : computePanelTotals([], getLiveRates().divEx, getLiveRates().chaosPerDiv);
      const bestPick = activeScan ? activeScan.bestPick : null;
      const filteredItems = getFilteredItems();
      const selItem = getSelectedItem();

      const panelChipsHtml = totals.nonZeroPanels
        .map(
          (p) =>
            `<div class="lens-sum-tile"><span class="lens-sum-lbl">${ctx.escHtml(p.label)} Total</span><strong class="lens-sum-val num">${ctx.escHtml(p.priceLabel)}</strong></div>`
        )
        .join("");

      const bestChipHtml = bestPick
        ? `<button id="lensBestPickChip" type="button" class="lens-best-chip" data-select-slot="${ctx.escHtml(bestPick.id)}" title="Click to inspect Best Pick">
            <span class="lens-best-kicker">BEST PICK</span>
            <span class="lens-best-name">${ctx.escHtml(bestPick.name)}</span>
            <strong class="lens-best-val num">${ctx.escHtml(bestPick.totalPriceLabel)}</strong>
          </button>`
        : "";

      const filterBtnsHtml = VALUE_FILTERS.map((f) => {
        const badge = f.id === "build" && totals.buildMatchCount > 0 ? ` (${totals.buildMatchCount})` : "";
        return `<button type="button" class="seg-btn ${filterMode === f.id ? "active" : ""}" data-lens-filter="${f.id}">${ctx.escHtml(f.label + badge)}</button>`;
      }).join("");

      const timingText = activeScan
        ? activeScan.isDemo
          ? `Demo Scan · ${activeScan.items.length} items · Live ${Math.round(activeScan.divinePrice)} Ex/Div`
          : `Matched ${activeScan.matchedCount}/${activeScan.totalSlots} · ${activeScan.elapsedMs}ms · ${(activeScan.templateCount || dbStatus.templateCount || 0).toLocaleString("en-US")} templates`
        : "Screenshot loaded";

      const warningsHtml =
        activeScan && Array.isArray(activeScan.warnings) && activeScan.warnings.length
          ? `<div class="subbox" style="padding:6px 10px;border-color:rgba(214,158,69,0.45);background:rgba(214,158,69,0.08);font-size:11px;color:#e8cfa0;">${ctx.ico("warn")} ${ctx.escHtml(activeScan.warnings.join(" · "))}</div>`
          : "";

      return `${toolbarHtml}${statusBannerHtml}${warningsHtml}
        <div class="lens-workspace">
          <div class="lens-stage-col">
            <div class="lens-summary-strip">
              ${panelChipsHtml}
              <div class="lens-sum-tile is-grand">
                <span class="lens-sum-lbl">Grand Total</span>
                <strong class="lens-sum-val num">${ctx.escHtml(totals.grandPriceLabel)}</strong>
              </div>
              ${bestChipHtml}
            </div>

            <div class="lens-filter-bar">
              <div class="seg-group lens-filter-group" role="tablist" aria-label="Filter items by value">${filterBtnsHtml}</div>
              <div class="lens-filter-right">
                <span id="lensShownCount" class="dim num" style="font-size:10.5px;">${filteredItems.length} shown</span>
                <button id="lensTogglePillsBtn" type="button" class="btn btn-sm ${showPills ? "btn-ghost is-pills-on" : "btn-ghost"}">Pills: ${showPills ? "On" : "Off"}</button>
              </div>
            </div>

            <div id="lensDropzone" class="lens-stage-wrap" title="Drop a new screenshot here or press Ctrl+V to re-scan">
              <div class="lens-canvas-box">
                <img id="lensStageImg" class="lens-stage-img" src="${ctx.escHtml(activeImageUrl)}" alt="Annotated Path of Exile 2 screenshot" draggable="false" />
                <div id="lensOverlayLayer" class="lens-overlay-layer">${renderOverlayPillsHtml(filteredItems)}</div>
              </div>
            </div>
          </div>

          <div class="lens-inspector-col">
            <div id="lensInspectorWrap">${renderInspectorCardHtml(selItem)}</div>

            <div class="lens-breakdown-card">
              <div class="lens-breakdown-hdr">
                <div class="seg-group" role="tablist" aria-label="Breakdown View">
                  <button type="button" class="seg-btn ${breakdownView === "grouped" ? "active" : ""}" data-lens-bview="grouped">Grouped</button>
                  <button type="button" class="seg-btn ${breakdownView === "slots" ? "active" : ""}" data-lens-bview="slots">All Slots</button>
                </div>
                <div class="search-input-wrap lens-search-compact">
                  <input id="lensBreakdownSearch" type="text" value="${ctx.escHtml(breakdownSearch)}" placeholder="Filter items..." aria-label="Filter scanned items" autocomplete="off" spellcheck="false" />
                </div>
              </div>
              <div id="lensBreakdownListWrap" class="lens-breakdown-list">${renderBreakdownRowsHtml(filteredItems)}</div>
            </div>

            <div class="lens-footer-bar">
              <button id="lensLogAllRoiBtn" type="button" class="btn btn-sm btn-brass" ${loggingRoi || !activeScan || !activeScan.items.length ? "disabled" : ""}>${ctx.ico("coin")} Log All to ROI Ledger</button>
              <span class="lens-timing-pill num">${ctx.escHtml(timingText)}</span>
            </div>
          </div>
        </div>`;
    }

    // ------------------------------------------------------------------------
    // Rendering Helpers (Sub-View 2: Exchange & Mechanics Cheat-Sheets)
    // ------------------------------------------------------------------------

    function renderConverterReadoutHtml() {
      const rates = getLiveRates();
      const conv = convertCurrencyAmount(convAmount, convUnit, rates.divEx, rates.chaosPerDiv);
      return `<div class="lens-conv-tile ${convUnit === "div" ? "is-source" : ""}" data-copy-val="${formatCompactNum(conv.div, 3)} Div" title="Click to copy">
        <span class="lens-conv-lbl">Divine Orb</span>
        <strong class="lens-conv-val is-gold num">${formatCompactNum(conv.div, conv.div >= 10 ? 2 : 3)} Div</strong>
      </div>
      <div class="lens-conv-tile ${convUnit === "chaos" ? "is-source" : ""}" data-copy-val="${formatCompactNum(conv.chaos, 1)} Chaos" title="Click to copy">
        <span class="lens-conv-lbl">Chaos Orb</span>
        <strong class="lens-conv-val is-cyan num">${formatCompactNum(conv.chaos, 1)} Chaos</strong>
      </div>
      <div class="lens-conv-tile ${convUnit === "ex" ? "is-source" : ""}" data-copy-val="${formatCompactNum(conv.ex, 1)} Ex" title="Click to copy">
        <span class="lens-conv-lbl">Exalted Orb</span>
        <strong class="lens-conv-val num">${formatCompactNum(conv.ex, 1)} Ex</strong>
      </div>`;
    }

    function renderMechanicRowsHtml(searchRes) {
      const items = searchRes.items || [];
      if (!items.length) {
        return `<div class="lens-breakdown-empty dim">${
          searchRes.isGlobalSearch
            ? `No PoE 2 items matched "${ctx.escHtml(mechSearch)}".`
            : "No live rates loaded in this category yet."
        }</div>`;
      }
      const icons = (typeof window !== "undefined" && (window.ICONS || window.ARC_ICONS)) || {};
      return items
        .map((it) => {
          const chg = typeof it.change7dPct === "number" && Number.isFinite(it.change7dPct) ? it.change7dPct : null;
          const isUp = chg == null ? true : chg >= 0;
          const spk = icons.sparklineSvg ? icons.sparklineSvg(it.sparkline7d || [], isUp, 62, 18) : "";
          const pxEx = Number(it.unitEx || 0);
          const pxCh = Number(it.unitChaos || 0);
          const pxDiv = Number(it.unitDiv || 0);
          const priceLabel = it.priceLabel || formatLensPrice(pxEx, getLiveRates().divEx, getLiveRates().chaosPerDiv);
          const subLabel =
            pxDiv >= 1
              ? `${Math.round(pxEx)} Ex`
              : pxCh >= 1
                ? `${Math.round(pxEx)} Ex`
                : pxCh >= 0.05
                  ? `${pxCh.toFixed(2)} C`
                  : "";
          const subText = [
            it.baseType || "",
            searchRes.isGlobalSearch && it._mechLabel ? it._mechLabel : "",
            it.volume ? `Vol ${it.volume}` : ""
          ]
            .filter(Boolean)
            .join(" · ");
          const tradeUrl = it.tradeUrl || buildFallbackTradeUrl(getActiveLeague(), it.name, it.baseType);

          return `<div class="lens-mech-row">
            <div class="lens-mech-item">
              ${renderIconBadgeHtml(it.iconUrl, it.name, "lens-ico-sm")}
              <div class="lens-mech-name-col">
                <div class="lens-mech-name">${ctx.escHtml(it.name)}</div>
                ${subText ? `<div class="lens-mech-sub dim num">${ctx.escHtml(subText)}</div>` : ""}
              </div>
            </div>
            <div class="lens-mech-spark hide-sm">${spk}</div>
            <div class="lens-mech-price num">
              <div class="lens-mech-px-main">${ctx.escHtml(priceLabel)}</div>
              <div class="lens-mech-px-sub">
                ${subLabel ? `<span class="dim">${ctx.escHtml(subLabel)}</span>` : ""}
                ${chg != null ? `<span class="${isUp ? "econ-delta-pos" : "econ-delta-neg"}">${chg >= 0 ? "+" : ""}${chg.toFixed(1)}%</span>` : ""}
              </div>
            </div>
            <button type="button" class="btn btn-sm btn-ghost lens-trade-btn" data-trade-url="${ctx.escHtml(tradeUrl)}" title="Search ${ctx.escHtml(it.name)} on PoE 2 Trade">${ctx.ico("trade")} Trade</button>
          </div>`;
        })
        .join("");
    }

    function renderCheatSheetSubViewHtml() {
      const d = cheatSheetData;
      const rates = getLiveRates();
      const league = getActiveLeague();
      const updated = d && d.updatedAt ? ` · ${ctx.shortTime(d.updatedAt)}` : "";
      const staleNote = d && d.stale ? " · Offline Fallback" : "";

      const converterCardHtml = `<div class="lens-converter-card">
        <div class="lens-conv-top">
          <div class="lens-conv-title-row">
            <strong class="lens-conv-title">Currency Exchange Calculator</strong>
            <span class="pill pill-amber pill-xs num">1 Div = ${formatCompactNum(rates.chaosPerDiv, 1)} Chaos = ${Math.round(rates.divEx)} Ex</span>
          </div>
          <span class="dim num" style="font-size:10.5px;">${ctx.escHtml(league)}${ctx.escHtml(updated)}${ctx.escHtml(staleNote)}</span>
        </div>
        <div class="lens-conv-controls">
          <input id="lensConvAmount" class="lens-conv-input num" type="number" min="0" step="any" value="${ctx.escHtml(convAmount)}" aria-label="Currency amount to convert" />
          <div class="seg-group" role="tablist" aria-label="Source Currency">
            <button type="button" class="seg-btn ${convUnit === "div" ? "active" : ""}" data-conv-unit="div">Divine</button>
            <button type="button" class="seg-btn ${convUnit === "chaos" ? "active" : ""}" data-conv-unit="chaos">Chaos</button>
            <button type="button" class="seg-btn ${convUnit === "ex" ? "active" : ""}" data-conv-unit="ex">Exalted</button>
          </div>
          <div class="lens-conv-presets">
            <button type="button" class="btn btn-sm btn-ghost lens-preset-btn" data-preset-amt="1" data-preset-unit="div">1 Div</button>
            <button type="button" class="btn btn-sm btn-ghost lens-preset-btn" data-preset-amt="5" data-preset-unit="div">5 Div</button>
            <button type="button" class="btn btn-sm btn-ghost lens-preset-btn" data-preset-amt="10" data-preset-unit="div">10 Div</button>
            <button type="button" class="btn btn-sm btn-ghost lens-preset-btn" data-preset-amt="100" data-preset-unit="chaos">100 Chaos</button>
            <button type="button" class="btn btn-sm btn-ghost lens-preset-btn" data-preset-amt="100" data-preset-unit="ex">100 Ex</button>
          </div>
        </div>
        <div id="lensConvReadout" class="lens-conv-readout">${renderConverterReadoutHtml()}</div>
      </div>`;

      if (cheatSheetLoading && !d) {
        return `${converterCardHtml}<div class="card">${ctx.renderSkeletonRows(6, "omen-skeleton-row")}</div>`;
      }

      if (cheatSheetError && !d) {
        return `${converterCardHtml}<div class="omen-inline-err">
          <span>${ctx.ico("warn")} ${ctx.escHtml(cheatSheetError)}</span>
          <button id="lensCheatRetryBtn" type="button" class="btn btn-sm">Retry</button>
        </div>`;
      }

      const helper = (d && d.exchangeHelper) || {};
      const buys = Array.isArray(helper.whatOneDivBuys) ? helper.whatOneDivBuys : [];
      const liqs = Array.isArray(helper.topLiquidations) ? helper.topLiquidations : [];

      const buysStripHtml = buys.length
        ? `<div class="lens-buys-strip">
            <span class="lens-buys-kicker">1 Div Buys</span>
            <div class="lens-buys-chips">
              ${buys
                .slice(0, 8)
                .map(
                  (b) =>
                    `<span class="lens-buy-chip num" title="${ctx.escHtml(b.name)}: ${ctx.escHtml(b.priceLabel || "")} each"><b>${ctx.escHtml(b.unitsLabel || formatCompactNum(b.unitsPerDiv, 1))}</b> ${ctx.escHtml(b.name.replace(/ Orb$/i, ""))}</span>`
                )
                .join("")}
            </div>
          </div>`
        : "";

      const liqDetailsHtml = liqs.length
        ? `<details class="clean-details lens-liq-details">
            <summary>
              <span style="display:inline-flex;align-items:center;gap:6px;">
                <span>Top Stackables to Liquidate</span>
                <span class="pill pill-amber pill-xs num">${liqs.length} high-volume</span>
              </span>
              <span class="summary-hint">Expand</span>
            </summary>
            <div class="lens-liq-grid mt-8">
              ${liqs
                .slice(0, 8)
                .map((it) => {
                  const chg = typeof it.change7dPct === "number" && Number.isFinite(it.change7dPct) ? it.change7dPct : null;
                  const isUp = chg == null ? true : chg >= 0;
                  return `<div class="lens-liq-card">
                    <div class="lens-liq-head">
                      ${renderIconBadgeHtml(it.iconUrl, it.name, "lens-ico-sm")}
                      <span class="lens-liq-name">${ctx.escHtml(it.name)}</span>
                    </div>
                    <div class="lens-liq-meta num">
                      <strong style="color:var(--gold-bright);">${ctx.escHtml(it.priceLabel || formatLensPrice(it.unitEx, rates.divEx, rates.chaosPerDiv))}</strong>
                      ${chg != null ? `<span class="${isUp ? "econ-delta-pos" : "econ-delta-neg"}">${chg >= 0 ? "+" : ""}${chg.toFixed(1)}%</span>` : ""}
                      ${it.volume ? `<span class="dim">Vol ${it.volume}</span>` : ""}
                    </div>
                  </div>`;
                })
                .join("")}
            </div>
          </details>`
        : "";

      const mechanics =
        d && Array.isArray(d.mechanics) && d.mechanics.length
          ? d.mechanics
          : DEFAULT_MECHANIC_DEFS.map((m) => ({ ...m, count: 0, items: [] }));
      const searchRes = normalizeCheatSheetSearch(mechanics, activeMechId, mechSearch);

      const mechTabsHtml = mechanics
        .map(
          (m) =>
            `<button type="button" class="lens-mech-tab ${!searchRes.isGlobalSearch && searchRes.activeMechanic.id === m.id ? "active" : ""}" data-mech-id="${ctx.escHtml(m.id)}">
              <span>${ctx.escHtml(m.label)}</span>
              ${m.count ? `<span class="lens-mech-cnt num">${m.count}</span>` : ""}
            </button>`
        )
        .join("");

      const metaLine = searchRes.isGlobalSearch
        ? `Global search across 12 mechanics · ${searchRes.totalMatches} match${searchRes.totalMatches === 1 ? "" : "es"}`
        : `${searchRes.activeMechanic.subtitle || searchRes.activeMechanic.label} · ${searchRes.totalMatches} priced`;

      return `${converterCardHtml}
        ${buysStripHtml}
        ${liqDetailsHtml}
        <div class="lens-mech-card">
          <div class="lens-mech-hdr">
            <div id="lensMechMeta" class="lens-mech-subtitle">${ctx.escHtml(metaLine)}</div>
            <div class="search-input-wrap lens-mech-search-wrap">
              <input id="lensMechSearch" type="text" value="${ctx.escHtml(mechSearch)}" placeholder="Search all 12 mechanics..." aria-label="Search PoE 2 mechanics cheat-sheet" autocomplete="off" spellcheck="false" />
              ${mechSearch ? `<button id="lensMechSearchClear" type="button" class="search-clear" aria-label="Clear mechanic search">x</button>` : ""}
            </div>
          </div>
          <div class="lens-mech-tabs" role="tablist" aria-label="PoE 2 Mechanics">${mechTabsHtml}</div>
          <div id="lensMechListWrap" class="lens-mech-list">${renderMechanicRowsHtml(searchRes)}</div>
        </div>`;
    }

    // ------------------------------------------------------------------------
    // Main Render & Lightweight Partial Updaters (Zero Input Focus Loss!)
    // ------------------------------------------------------------------------

    function bindDynamicHandlers(root) {
      if (!root) return;

      // Top sub-view switcher
      root.querySelectorAll("[data-lens-subview]").forEach((b) => {
        b.onclick = () => openSubView(b.dataset.lensSubview || "scanner");
      });

      const syncBtn = document.getElementById("lensSyncIconsBtn");
      if (syncBtn) syncBtn.onclick = () => syncTemplates();

      const refCheatBtn = document.getElementById("lensRefreshCheatBtn");
      if (refCheatBtn) refCheatBtn.onclick = () => fetchCheatSheet(true);

      // Scanner toolbar controls
      root.querySelectorAll("[data-lens-mode]").forEach((b) => {
        b.onclick = () => {
          const nextMode = b.dataset.lensMode || "auto";
          if (nextMode === selectedMode) return;
          selectedMode = nextMode;
          if (lastImageBase64 && activeScan && !activeScan.isDemo) {
            scanImageBase64(lastImageBase64, activeImageUrl, selectedMode);
          } else {
            render();
          }
        };
      });

      const fileInput = document.getElementById("lensFileInput");
      if (fileInput) {
        fileInput.onchange = () => {
          const f = fileInput.files && fileInput.files[0];
          if (f) handleImageFile(f);
          fileInput.value = "";
        };
      }
      const triggerUpload = () => {
        const fi = document.getElementById("lensFileInput");
        if (fi && typeof fi.click === "function") fi.click();
      };
      const upBtn = document.getElementById("lensUploadBtn");
      if (upBtn) upBtn.onclick = triggerUpload;
      const dropUpBtn = document.getElementById("lensDropUploadBtn");
      if (dropUpBtn) dropUpBtn.onclick = triggerUpload;

      const pasteBtn = document.getElementById("lensPasteBtn");
      if (pasteBtn) pasteBtn.onclick = () => readClipboardImageManual();

      const demoBtn = document.getElementById("lensDemoBtn");
      if (demoBtn) demoBtn.onclick = () => loadDemoScan();
      const dropDemoBtn = document.getElementById("lensDropDemoBtn");
      if (dropDemoBtn) dropDemoBtn.onclick = () => loadDemoScan();

      const clearBtn = document.getElementById("lensClearBtn");
      if (clearBtn) clearBtn.onclick = () => clearScan();

      const dismissErrBtn = document.getElementById("lensDismissErrBtn");
      if (dismissErrBtn) {
        dismissErrBtn.onclick = () => {
          scanError = "";
          render();
        };
      }

      // Dropzone drag-and-drop
      const dz = document.getElementById("lensDropzone");
      if (dz) {
        const onDragOver = (ev) => {
          if (ev && typeof ev.preventDefault === "function") ev.preventDefault();
          if (dz.classList) dz.classList.add("is-dragover");
        };
        const onDragLeave = () => {
          if (dz.classList) dz.classList.remove("is-dragover");
        };
        const onDrop = (ev) => {
          if (ev && typeof ev.preventDefault === "function") ev.preventDefault();
          if (ev && typeof ev.stopPropagation === "function") ev.stopPropagation();
          if (dz.classList) dz.classList.remove("is-dragover");
          const dt = ev && ev.dataTransfer;
          const file = dt && dt.files && dt.files[0];
          if (file) handleImageFile(file);
        };
        dz.ondragenter = onDragOver;
        dz.ondragover = onDragOver;
        dz.ondragleave = onDragLeave;
        dz.ondrop = onDrop;
      }

      // Value filter buttons & Show Pills toggle
      root.querySelectorAll("[data-lens-filter]").forEach((b) => {
        b.onclick = () => {
          filterMode = b.dataset.lensFilter || "all";
          refreshFilteredViews();
        };
      });

      const pillsBtn = document.getElementById("lensTogglePillsBtn");
      if (pillsBtn) {
        pillsBtn.onclick = () => {
          showPills = !showPills;
          render();
        };
      }

      // Best pick chip
      const bestChip = document.getElementById("lensBestPickChip");
      if (bestChip) {
        bestChip.onclick = () => selectSlot(bestChip.dataset.selectSlot, true);
      }

      // Breakdown view switcher & search (preserves input focus!)
      root.querySelectorAll("[data-lens-bview]").forEach((b) => {
        b.onclick = () => {
          breakdownView = b.dataset.lensBview || "grouped";
          refreshFilteredViews();
        };
      });

      const bSearch = document.getElementById("lensBreakdownSearch");
      if (bSearch) {
        bSearch.oninput = () => {
          breakdownSearch = bSearch.value;
          refreshFilteredViews();
        };
      }

      // Log All to ROI CTA
      const logAllBtn = document.getElementById("lensLogAllRoiBtn");
      if (logAllBtn) {
        logAllBtn.onclick = () => {
          if (!activeScan) return;
          const label = activeScan.totals.nonZeroPanels.map((p) => p.label).join(" + ") || "Stash Lens";
          logItemsToRoi(activeScan.items, label);
        };
      }

      bindOverlayAndListHandlers();
      bindInspectorActions();

      // Cheat-Sheet Sub-View Controls
      const retryCheat = document.getElementById("lensCheatRetryBtn");
      if (retryCheat) retryCheat.onclick = () => fetchCheatSheet(true);

      const convInput = document.getElementById("lensConvAmount");
      if (convInput) {
        convInput.oninput = () => {
          convAmount = convInput.value;
          updateConverterReadoutOnly();
        };
      }
      root.querySelectorAll("[data-conv-unit]").forEach((b) => {
        b.onclick = () => {
          convUnit = b.dataset.convUnit || "div";
          root.querySelectorAll("[data-conv-unit]").forEach((x) => {
            x.classList.toggle("active", x.dataset.convUnit === convUnit);
          });
          updateConverterReadoutOnly();
        };
      });
      root.querySelectorAll(".lens-preset-btn").forEach((b) => {
        b.onclick = () => {
          convAmount = String(b.dataset.presetAmt || "1");
          convUnit = String(b.dataset.presetUnit || "div");
          const inp = document.getElementById("lensConvAmount");
          if (inp) inp.value = convAmount;
          root.querySelectorAll("[data-conv-unit]").forEach((x) => {
            x.classList.toggle("active", x.dataset.convUnit === convUnit);
          });
          updateConverterReadoutOnly();
        };
      });
      bindConverterCopyTiles();

      root.querySelectorAll("[data-mech-id]").forEach((b) => {
        b.onclick = () => {
          activeMechId = b.dataset.mechId || "currency";
          mechSearch = "";
          render();
        };
      });

      const mSearch = document.getElementById("lensMechSearch");
      if (mSearch) {
        mSearch.oninput = () => {
          mechSearch = mSearch.value;
          updateCheatSheetListOnly();
        };
      }
      const mClear = document.getElementById("lensMechSearchClear");
      if (mClear) {
        mClear.onclick = () => {
          mechSearch = "";
          render();
        };
      }
      bindMechanicTradeButtons();
    }

    function bindConverterCopyTiles() {
      const wrap = document.getElementById("lensConvReadout");
      if (!wrap) return;
      wrap.querySelectorAll("[data-copy-val]").forEach((tile) => {
        tile.onclick = () => {
          const val = tile.dataset.copyVal;
          if (val && typeof ctx.copyText === "function") {
            ctx.copyText(val);
            ctx.showToast(`Copied ${val}`);
          }
        };
      });
    }

    function updateConverterReadoutOnly() {
      const wrap = document.getElementById("lensConvReadout");
      if (!wrap) return;
      wrap.innerHTML = renderConverterReadoutHtml();
      bindConverterCopyTiles();
    }

    function bindMechanicTradeButtons() {
      const wrap = document.getElementById("lensMechListWrap");
      if (!wrap) return;
      wrap.querySelectorAll(".lens-trade-btn").forEach((b) => {
        b.onclick = () => {
          const u = b.dataset.tradeUrl;
          if (u && typeof ctx.openExternalUrl === "function") ctx.openExternalUrl(u);
        };
      });
    }

    function updateCheatSheetListOnly() {
      const mechanics =
        cheatSheetData && Array.isArray(cheatSheetData.mechanics) && cheatSheetData.mechanics.length
          ? cheatSheetData.mechanics
          : DEFAULT_MECHANIC_DEFS.map((m) => ({ ...m, count: 0, items: [] }));
      const searchRes = normalizeCheatSheetSearch(mechanics, activeMechId, mechSearch);
      const wrap = document.getElementById("lensMechListWrap");
      if (wrap) wrap.innerHTML = renderMechanicRowsHtml(searchRes);
      const meta = document.getElementById("lensMechMeta");
      if (meta) {
        meta.textContent = searchRes.isGlobalSearch
          ? `Global search across 12 mechanics · ${searchRes.totalMatches} match${searchRes.totalMatches === 1 ? "" : "es"}`
          : `${searchRes.activeMechanic.subtitle || searchRes.activeMechanic.label} · ${searchRes.totalMatches} priced`;
      }
      bindMechanicTradeButtons();
    }

    function bindInspectorActions() {
      const item = getSelectedItem();
      const trBtn = document.getElementById("lensInspTradeBtn");
      if (trBtn) {
        trBtn.onclick = () => {
          const u = trBtn.dataset.url;
          if (u && typeof ctx.openExternalUrl === "function") ctx.openExternalUrl(u);
        };
      }
      const cpBtn = document.getElementById("lensInspCopyBtn");
      if (cpBtn) {
        cpBtn.onclick = () => {
          const text = cpBtn.dataset.copy;
          if (text && typeof ctx.copyText === "function") {
            ctx.copyText(text);
            ctx.showToast(`Copied "${text}"`);
          }
        };
      }
      const roiBtn = document.getElementById("lensInspRoiBtn");
      if (roiBtn && item) {
        roiBtn.onclick = () => logItemsToRoi([item], item.panelLabel || "Stash Lens");
      }
    }

    function setHoverHighlight(slotIds, on) {
      const ids = Array.isArray(slotIds) ? slotIds : [slotIds];
      const idSet = new Set(ids.filter(Boolean));
      const overlay = document.getElementById("lensOverlayLayer");
      if (overlay) {
        overlay.querySelectorAll(".lens-slot-box").forEach((el) => {
          if (idSet.has(el.dataset.slotId)) el.classList.toggle("is-hovered", on);
        });
      }
      const list = document.getElementById("lensBreakdownListWrap");
      if (list) {
        list.querySelectorAll(".lens-item-row").forEach((el) => {
          const rowIds = String(el.dataset.slotIds || "").split(/\s+/);
          if (rowIds.some((rid) => idSet.has(rid))) el.classList.toggle("is-hovered", on);
        });
      }
    }

    function selectSlot(slotId, pulse = false) {
      if (!slotId || !activeScan) return;
      selectedSlotId = slotId;
      const inspWrap = document.getElementById("lensInspectorWrap");
      if (inspWrap) inspWrap.innerHTML = renderInspectorCardHtml(getSelectedItem());
      bindInspectorActions();

      const overlay = document.getElementById("lensOverlayLayer");
      if (overlay) {
        overlay.querySelectorAll(".lens-slot-box").forEach((el) => {
          const act = el.dataset.slotId === selectedSlotId;
          el.classList.toggle("is-selected", act);
          if (act && pulse) {
            el.classList.remove("is-pulsing");
            el.classList.add("is-pulsing");
            setTimeout(() => el.classList && el.classList.remove("is-pulsing"), 700);
          }
        });
      }
      const list = document.getElementById("lensBreakdownListWrap");
      if (list) {
        list.querySelectorAll(".lens-item-row").forEach((el) => {
          const rowIds = String(el.dataset.slotIds || "").split(/\s+/);
          el.classList.toggle("is-selected", rowIds.includes(selectedSlotId));
        });
      }
    }

    function bindOverlayAndListHandlers() {
      const overlay = document.getElementById("lensOverlayLayer");
      if (overlay) {
        overlay.querySelectorAll(".lens-slot-box").forEach((el) => {
          const sid = el.dataset.slotId;
          el.onclick = () => selectSlot(sid, false);
          el.onmouseenter = () => setHoverHighlight([sid], true);
          el.onmouseleave = () => setHoverHighlight([sid], false);
        });
      }
      const list = document.getElementById("lensBreakdownListWrap");
      if (list) {
        list.querySelectorAll(".lens-item-row").forEach((el) => {
          const sid = el.dataset.selectSlot;
          const allIds = String(el.dataset.slotIds || sid).split(/\s+/).filter(Boolean);
          el.onclick = () => selectSlot(sid, true);
          el.onmouseenter = () => setHoverHighlight(allIds, true);
          el.onmouseleave = () => setHoverHighlight(allIds, false);
        });
      }
    }

    function refreshFilteredViews() {
      const filtered = getFilteredItems();
      const root = document.getElementById("lensRoot");
      if (root) {
        root.querySelectorAll("[data-lens-filter]").forEach((b) => {
          b.classList.toggle("active", b.dataset.lensFilter === filterMode);
        });
        root.querySelectorAll("[data-lens-bview]").forEach((b) => {
          b.classList.toggle("active", b.dataset.lensBview === breakdownView);
        });
      }
      const cnt = document.getElementById("lensShownCount");
      if (cnt) cnt.textContent = `${filtered.length} shown`;
      const overlay = document.getElementById("lensOverlayLayer");
      if (overlay) overlay.innerHTML = renderOverlayPillsHtml(filtered);
      const list = document.getElementById("lensBreakdownListWrap");
      if (list) list.innerHTML = renderBreakdownRowsHtml(filtered);
      bindOverlayAndListHandlers();
    }

    function render() {
      const root = document.getElementById("lensRoot");
      if (!root) return;
      const rates = getLiveRates();
      const rightHeaderHtml =
        activeSubView === "scanner"
          ? `<div class="lens-subnav-right">
              ${renderDbStatusPillHtml()}
              <button id="lensSyncIconsBtn" type="button" class="btn btn-sm btn-ghost" ${dbStatus.syncing ? "disabled" : ""} title="Download & cache PoE 2 item icons for local matching">${ctx.ico("refresh")} Sync Icons</button>
            </div>`
          : `<div class="lens-subnav-right">
              <span class="pill pill-xs num hide-sm">1 Div = ${formatCompactNum(rates.chaosPerDiv, 1)} C · ${Math.round(rates.divEx)} Ex</span>
              <button id="lensRefreshCheatBtn" type="button" class="btn btn-sm btn-ghost" ${cheatSheetLoading ? "disabled" : ""}>${ctx.ico("refresh")} Refresh</button>
            </div>`;

      root.innerHTML = `<div class="lens-shell">
        <div class="lens-subnav-bar">
          <div class="seg-group" role="tablist" aria-label="Stash Lens Sections">
            <button type="button" class="seg-btn ${activeSubView === "scanner" ? "active" : ""}" role="tab" aria-selected="${activeSubView === "scanner"}" data-lens-subview="scanner">Screenshot Lens</button>
            <button type="button" class="seg-btn ${activeSubView === "cheatsheet" ? "active" : ""}" role="tab" aria-selected="${activeSubView === "cheatsheet"}" data-lens-subview="cheatsheet">Exchange &amp; Mechanics</button>
          </div>
          ${rightHeaderHtml}
        </div>
        <div class="lens-body">
          ${activeSubView === "scanner" ? renderScannerSubViewHtml() : renderCheatSheetSubViewHtml()}
        </div>
      </div>`;

      bindDynamicHandlers(root);
    }

    // ------------------------------------------------------------------------
    // Public Lifecycle & Test Hooks
    // ------------------------------------------------------------------------

    function openSubView(view) {
      const next = view === "cheatsheet" ? "cheatsheet" : "scanner";
      activeSubView = next;
      render();
      if (next === "cheatsheet") {
        fetchCheatSheet(false);
      } else {
        fetchStatus();
      }
    }

    async function onTabActivated() {
      if (!isActive && typeof window !== "undefined" && typeof window.addEventListener === "function") {
        window.addEventListener("paste", handleGlobalPaste);
      }
      isActive = true;
      render();
      await fetchStatus();
      if (activeSubView === "cheatsheet") {
        await fetchCheatSheet(false);
      } else if (!cheatSheetData && ctx.isLocalBridge) {
        fetchCheatSheet(false);
      }
    }

    function onTabDeactivated() {
      isActive = false;
      if (typeof window !== "undefined" && typeof window.removeEventListener === "function") {
        window.removeEventListener("paste", handleGlobalPaste);
      }
    }

    function setStateForTest(patch) {
      if (!patch || typeof patch !== "object") return;
      if (typeof patch.activeSubView === "string") activeSubView = patch.activeSubView;
      if (typeof patch.selectedMode === "string") selectedMode = patch.selectedMode;
      if (typeof patch.filterMode === "string") filterMode = patch.filterMode;
      if (typeof patch.showPills === "boolean") showPills = patch.showPills;
      if (typeof patch.breakdownView === "string") breakdownView = patch.breakdownView;
      if (typeof patch.breakdownSearch === "string") breakdownSearch = patch.breakdownSearch;
      if (typeof patch.activeMechId === "string") activeMechId = patch.activeMechId;
      if (typeof patch.mechSearch === "string") mechSearch = patch.mechSearch;
      if (patch.convAmount != null) convAmount = String(patch.convAmount);
      if (typeof patch.convUnit === "string") convUnit = patch.convUnit;
      if (patch.dbStatus && typeof patch.dbStatus === "object") dbStatus = { ...dbStatus, ...patch.dbStatus };
      if (patch.cheatSheetData !== undefined) {
        cheatSheetData = patch.cheatSheetData;
        cheatSheetFetchedAt = patch.cheatSheetData ? Date.now() : 0;
      }
      if (patch.activeScan !== undefined) {
        if (patch.activeScan) {
          applyScanResult(patch.activeScan, patch.activeImageUrl || activeImageUrl);
          return;
        }
        activeScan = null;
      }
      if (typeof patch.activeImageUrl === "string") activeImageUrl = patch.activeImageUrl;
      if (typeof patch.selectedSlotId === "string") selectedSlotId = patch.selectedSlotId;
      render();
    }

    function getState() {
      return {
        isActive,
        activeSubView,
        selectedMode,
        dbStatus: { ...dbStatus },
        scanBusy,
        scanError,
        activeImageUrl,
        activeScan,
        selectedSlotId,
        filterMode,
        showPills,
        breakdownView,
        breakdownSearch,
        cheatSheetData,
        activeMechId,
        mechSearch,
        convAmount,
        convUnit
      };
    }

    return {
      onTabActivated,
      onTabDeactivated,
      openSubView,
      fetchStatus,
      syncTemplates,
      handleImageFile,
      scanImageBase64,
      applyScanResult,
      loadDemoScan,
      clearScan,
      selectSlot,
      logItemsToRoi,
      fetchCheatSheet,
      render,
      setStateForTest,
      getState,
      handleGlobalPaste
    };
  }

  if (typeof globalScope !== "undefined") {
    globalScope.OmenLensHelpers = OmenLensHelpers;
    globalScope.OmenLensCore = OmenLensHelpers;
    globalScope.OmenModules = globalScope.OmenModules || {};
    globalScope.OmenModules.createToolsLens = createToolsLens;
  }

  if (typeof module !== "undefined" && module.exports) {
    module.exports = { OmenLensHelpers, createToolsLens };
  }
})(typeof window !== "undefined" ? window : globalThis);
