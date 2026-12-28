/* ==========================================================================
   Omen — Buy vs. Craft Pure Display Adapter & Card Renderer (Rust SSOT)
   Used by Ctrl+D Popup (ui/assets/popup.js), Gear Tab Craft Lab (craft_lab.js),
   and Node unit tests (dual browser + CommonJS export).
   ========================================================================== */
(() => {
  "use strict";

  const VERDICT_META = {
    LOCKED_BUY: { badgeLabel: "LOCKED — BUY", badgeClass: "is-locked" },
    BUY: { badgeLabel: "CHEAPER TO BUY", badgeClass: "is-buy" },
    CRAFT: { badgeLabel: "CRAFT (+EV)", badgeClass: "is-craft" },
    SELL_AND_BUY: { badgeLabel: "SELL AS-IS", badgeClass: "is-sell" },
    HOLD_OR_CRAFT: { badgeLabel: "CRAFT / COMPARE", badgeClass: "is-hold" }
  };

  function escHtml(s) {
    return String(s == null ? "" : s)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;")
      .replace(/'/g, "&#39;");
  }

  function fin(v, fallback = 0) {
    const n = Number(v);
    return Number.isFinite(n) ? n : fallback;
  }

  function firstPositiveNum() {
    for (let i = 0; i < arguments.length; i++) {
      const n = Number(arguments[i]);
      if (Number.isFinite(n) && n > 0) return n;
    }
    return null;
  }

  function resolveDivineRate(divineRate) {
    const d = Number(divineRate);
    return (Number.isFinite(d) && d > 1) ? d : 300;
  }

  function formatCost(costEx, divineRate) {
    const ex = Number(costEx);
    if (!Number.isFinite(ex) || ex <= 0) return "—";
    const divRate = resolveDivineRate(divineRate);
    if (ex >= divRate) {
      const divVal = ex / divRate;
      const divStr = divVal >= 10 ? divVal.toFixed(1) : Number(divVal.toFixed(2)).toString();
      return `~${divStr} Div`;
    }
    if (ex >= 20) return `~${Math.round(ex)} Ex`;
    if (ex >= 1) return `~${Number(ex.toFixed(1))} Ex`;
    return `~${ex.toFixed(2)} Ex`;
  }

  function fmtAttempts(n) {
    const v = fin(n, 0);
    if (v <= 0) return "—";
    if (v >= 10) return String(Math.round(v));
    return String(Number(v.toFixed(1)));
  }

  function fmtSignedPct(v) {
    const n = fin(v, 0);
    return `${n >= 0 ? "+" : ""}${n.toFixed(1)}%`;
  }

  function formatEvSummary(evDpsPct, evEhpPct) {
    const dps = fin(evDpsPct, 0);
    const ehp = fin(evEhpPct, 0);
    const parts = [];
    if (Math.abs(dps) >= 0.05 || Math.abs(ehp) < 0.1) {
      parts.push(`${fmtSignedPct(dps)} E[DPS]`);
    }
    if (Math.abs(ehp) >= 0.1) {
      parts.push(`${fmtSignedPct(ehp)} E[eHP]`);
    }
    return parts.join(" / ") || "+0.0% E[DPS]";
  }

  function normalizeVerdictCode(rawCode) {
    const up = String(rawCode || "").trim().toUpperCase().replace(/[\s-]+/g, "_");
    if (up === "LOCKED_BUY" || up === "LOCKED") return "LOCKED_BUY";
    if (up === "BUY" || up === "BUY_UPGRADE" || up === "CHEAPER_TO_BUY") return "BUY";
    if (up === "CRAFT" || up === "CRAFT_EV") return "CRAFT";
    if (up === "SELL_AND_BUY" || up === "SELL_AS_IS" || up === "SELL") return "SELL_AND_BUY";
    return "HOLD_OR_CRAFT";
  }

  function extractChaosRateFromObj(obj, safeDiv) {
    if (!obj || typeof obj !== "object") return null;
    const direct = firstPositiveNum(obj.chaosRate, obj.chaosEx, obj.chaosToEx, obj.exPerChaos);
    if (direct != null) return direct;
    const cPerDiv = firstPositiveNum(obj.chaosDivinePrice, obj.chaosPerDiv, obj.chaosPerDivine);
    if (cPerDiv != null) return safeDiv / cPerDiv;
    return null;
  }

  function resolveChaosRate(rawChaosRate, divRate, fallbackPayload = null) {
    const safeDiv = resolveDivineRate(divRate);
    const c = Number(rawChaosRate);
    if (Number.isFinite(c) && c > 0) return c;
    const fromPayload = extractChaosRateFromObj(fallbackPayload, safeDiv);
    if (fromPayload != null) return fromPayload;
    return safeDiv / 20;
  }

  function parseDisplayEx(displayStr, divRate, chaosRate = null) {
    const s = String(displayStr || "").trim();
    if (!s) return null;
    const m = s.match(/([\d,.]+)\s*(div|divine|ex|exalted|chaos|c)\b/i);
    if (!m) return null;
    const num = Number(m[1].replace(/,/g, ""));
    if (!Number.isFinite(num) || num <= 0) return null;
    const unit = m[2].toLowerCase();
    if (unit.startsWith("div")) return num * divRate;
    if (unit === "chaos" || unit === "c") return num * resolveChaosRate(chaosRate, divRate);
    return num;
  }

  function extractMarketInfo(livePriceResult, divRate, fallbackChaosRate = null) {
    const empty = {
      fairEx: null,
      fastEx: null,
      highEx: null,
      hasMarket: false,
      confidence: "",
      listingCount: 0,
      tradeUrl: ""
    };
    if (!livePriceResult || typeof livePriceResult !== "object" || livePriceResult.ok === false) {
      return empty;
    }

    const safeDiv = resolveDivineRate(
      firstPositiveNum(divRate, livePriceResult.divineRate, livePriceResult.divRate, livePriceResult.divinePrice)
    );
    const chaosRate = resolveChaosRate(
      firstPositiveNum(
        extractChaosRateFromObj(livePriceResult, safeDiv),
        fallbackChaosRate
      ),
      safeDiv
    );

    let fairEx = firstPositiveNum(
      livePriceResult.fairEx,
      livePriceResult.medianEx,
      livePriceResult.fastEx,
      livePriceResult.minEx,
      livePriceResult.marketFairEx,
      livePriceResult.exaltedEquiv
    );
    let fastEx = firstPositiveNum(
      livePriceResult.fastEx,
      livePriceResult.minEx
    );
    let highEx = firstPositiveNum(
      livePriceResult.highEx,
      livePriceResult.maxEx
    );

    const listings = Array.isArray(livePriceResult.listings) ? livePriceResult.listings : [];
    if ((fairEx == null || fastEx == null || highEx == null) && listings.length > 0) {
      const vals = [];
      for (let i = 0; i < listings.length; i++) {
        const l = listings[i];
        if (!l || typeof l !== "object") continue;
        let ex = firstPositiveNum(l.exaltedEquiv);
        if (ex == null && Number.isFinite(Number(l.price)) && Number(l.price) > 0) {
          const cur = String(l.currency || "").toLowerCase().trim();
          if (cur === "exalted" || cur === "ex" || cur === "exa" || cur === "exalted orb") ex = Number(l.price);
          else if (cur === "divine" || cur === "div" || cur === "divine orb") ex = Number(l.price) * safeDiv;
          else if (cur === "chaos" || cur === "c" || cur === "chaos orb") {
            ex = Number(l.price) * resolveChaosRate(firstPositiveNum(l.chaosRate, l.chaosEx, chaosRate), safeDiv);
          }
        }
        if (ex == null && l.display) ex = parseDisplayEx(l.display, safeDiv, firstPositiveNum(l.chaosRate, l.chaosEx, chaosRate));
        if (ex != null && ex > 0) vals.push(ex);
      }
      if (vals.length > 0) {
        vals.sort((a, b) => a - b);
        const mid = Math.floor(vals.length / 2);
        if (fairEx == null) {
          fairEx = vals.length % 2 === 1 ? vals[mid] : (vals[mid - 1] + vals[mid]) / 2;
        }
        if (fastEx == null) fastEx = vals[0];
        if (highEx == null) highEx = vals[Math.min(vals.length - 1, Math.floor(vals.length * 0.75))];
      }
    }

    if (fairEx == null) {
      fairEx = parseDisplayEx(
        livePriceResult.fairDisplay || livePriceResult.medianPriceDisplay || livePriceResult.fastDisplay || livePriceResult.minPriceDisplay,
        safeDiv,
        chaosRate
      );
    }
    if (fastEx == null) {
      fastEx = parseDisplayEx(livePriceResult.fastDisplay || livePriceResult.minPriceDisplay, safeDiv, chaosRate);
    }
    if (highEx == null) {
      highEx = parseDisplayEx(livePriceResult.highDisplay, safeDiv, chaosRate);
    }

    const rawCount = Number(
      livePriceResult.listingCount != null
        ? livePriceResult.listingCount
        : (livePriceResult.total != null ? livePriceResult.total : listings.length)
    );
    const listingCount = Number.isFinite(rawCount) && rawCount > 0 ? Math.floor(rawCount) : 0;
    const confidence = String(livePriceResult.confidence || "").trim();
    const tradeUrl = String(livePriceResult.tradeUrl || livePriceResult.url || "").trim();

    return {
      fairEx: (fairEx != null && Number.isFinite(fairEx) && fairEx > 0) ? fairEx : null,
      fastEx: (fastEx != null && Number.isFinite(fastEx) && fastEx > 0) ? fastEx : null,
      highEx: (highEx != null && Number.isFinite(highEx) && highEx > 0) ? highEx : null,
      hasMarket: fairEx != null && Number.isFinite(fairEx) && fairEx > 0,
      confidence,
      listingCount,
      tradeUrl
    };
  }

  function resolveActionCostEx(act, divRate) {
    if (!act || typeof act !== "object") return null;
    const direct = Number(act.costEx);
    if (Number.isFinite(direct) && direct > 0) return direct;
    const divVal = Number(act.costDiv);
    if (Number.isFinite(divVal) && divVal > 0) return divVal * divRate;
    return null;
  }

  function isDeterministicAction(act, craftData = null) {
    if (!act || typeof act !== "object") return false;
    if (act.deterministic === true) return true;
    if (act.deterministic === false) return false;
    const cat = String(act.category || "").trim().toLowerCase();
    const id = String(act.id || "").trim().toLowerCase();
    if (cat === "emotion" || id.startsWith("emotion_")) return true;
    if (cat === "essence" || id.startsWith("essence_")) {
      const rarity = String(act.rarity || (craftData && craftData.rarity) || "").trim().toUpperCase();
      if (rarity === "MAGIC") return true;
      if (rarity === "RARE") return false;
      const warn = String(act.warning || "");
      if (/removes?\s+1\s+random|random\s+(?:non-fractured\s+)?mod/i.test(warn)) return false;
      if (act.brickWarning === true) return false;
      const nameLo = String(act.name || act.label || id).toLowerCase();
      if (/\b(?:perfect\s+essence|corrupted\s+essence|essence\s+of\s+(?:hysteria|horror|insanity|delirium|abyss))\b/.test(nameLo)
        || /essence_(?:perfect|corrupted|of_hysteria|of_horror|of_insanity|of_delirium|of_abyss)/.test(id)) {
        return false;
      }
      if (/\b(?:lesser|greater)\s+essence\b/.test(nameLo) || /essence_(?:lesser|greater)_/.test(id)) {
        return true;
      }
      const hit = Number(act.hitChancePct);
      if (Number.isFinite(hit) && hit > 0 && hit < 99.5) return false;
      return Number(act.poolSize) === 1;
    }
    return Number(act.poolSize) === 1;
  }

  function clampHitChance(rawHit) {
    const n = Number(rawHit);
    if (!Number.isFinite(n) || n <= 0) return 0;
    return Math.max(0, Math.min(100, n));
  }

  function computeExpectedAttempts(hitChancePct, act = null, craftData = null) {
    if (isDeterministicAction(act, craftData)) return 1;
    const safeHit = clampHitChance(hitChancePct);
    if (safeHit <= 0) return 0;
    return Math.min(200, Math.max(1, 100 / safeHit));
  }

  function pickBestCraftAction(actions) {
    if (!Array.isArray(actions) || !actions.length) return null;
    let bestPos = null;
    for (let i = 0; i < actions.length; i++) {
      const a = actions[i];
      if (!a || typeof a !== "object") continue;
      const epe = Number(a.evPerExalt);
      if (!Number.isFinite(epe) || epe <= 0) continue;
      if (!bestPos) {
        bestPos = a;
      } else {
        const bEpe = Number(bestPos.evPerExalt);
        const aEv = fin(a.evScore, -Infinity);
        const bEv = fin(bestPos.evScore, -Infinity);
        const aHit = fin(a.hitChancePct, 0);
        const bHit = fin(bestPos.hitChancePct, 0);
        if (epe > bEpe || (epe === bEpe && (aEv > bEv || (aEv === bEv && aHit > bHit)))) {
          bestPos = a;
        }
      }
    }
    if (bestPos) return bestPos;
    let bestEv = null;
    for (let i = 0; i < actions.length; i++) {
      const a = actions[i];
      if (!a || typeof a !== "object") continue;
      const aEv = Number(a.evScore);
      if (!Number.isFinite(aEv)) continue;
      if (!bestEv) {
        bestEv = a;
      } else {
        const bEv = Number(bestEv.evScore);
        const aHit = fin(a.hitChancePct, 0);
        const bHit = fin(bestEv.hitChancePct, 0);
        if (aEv > bEv || (aEv === bEv && aHit > bHit)) {
          bestEv = a;
        }
      }
    }
    return bestEv || actions[0] || null;
  }

  function buildFallbackHeadline(verdict, info) {
    const mkt = formatCost(info.marketFairEx, info.divRate);
    const step = formatCost(info.singleStepCostEx, info.divRate);
    const exp = formatCost(info.expectedHitCostEx, info.divRate);
    if (verdict === "LOCKED_BUY") {
      return info.hasMarketComp ? `Locked Item (${mkt}) — Buy Upgrade` : "Locked Item — Buy Upgrade on Market";
    }
    if (verdict === "SELL_AND_BUY") {
      return info.hasMarketComp ? `Sell As-Is (${mkt}) — Buy Upgrade` : "Sell As-Is — Buy Upgrade";
    }
    if (verdict === "CRAFT") {
      return info.singleStepCostEx != null
        ? `Craft Step +EV · ${step} / attempt (${exp} expected)`
        : `Craft Step +EV · ${Math.round(info.hitChancePct || 0)}% Hit Odds`;
    }
    if (verdict === "BUY") {
      return info.hasMarketComp ? `Cheaper to Buy · Comp ${mkt}` : "Cheaper to Buy Upgrade";
    }
    return info.hasMarketComp ? `Compare Craft vs ${mkt} Comp` : "Fetch Market Comp to Compare";
  }

  function buildFallbackRationale(verdict, info) {
    const act = info.bestActionLabel || "Best craft action";
    const evTxt = formatEvSummary(info.evDpsPct, info.evEhpPct);
    if (verdict === "LOCKED_BUY") {
      return info.lockReason || "This item cannot be crafted further — shop Trade 2 for a direct upgrade.";
    }
    if (info.hasMarketComp) {
      const mkt = formatCost(info.marketFairEx, info.divRate);
      return `${act} (${Math.round(info.hitChancePct || 0)}% hit, ${evTxt}) compared against ~${mkt} live market comps.`;
    }
    return `${act} gives ${evTxt} at ${Math.round(info.hitChancePct || 0)}% hit. Fetch a live market comp to confirm Buy vs. Craft.`;
  }

  /**
   * Pure display adapter over canonical Rust `craftData.buyVsCraft` SSOT.
   * Never invents divergent heuristic verdicts client-side; merges a fresher
   * `liveMarket` display price band only as a transient preview while Rust refreshes.
   */
  function adaptBackendVerdict(craftData, livePriceResult, optsOrDivineRate) {
    const optsObj = (optsOrDivineRate && typeof optsOrDivineRate === "object") ? optsOrDivineRate : null;
    const rawDivRate = optsObj
      ? (optsObj.divineRate ?? optsObj.divRate)
      : optsOrDivineRate;
    const divRate = resolveDivineRate(
      firstPositiveNum(
        rawDivRate,
        craftData && craftData.buyVsCraft && (craftData.buyVsCraft.divRate ?? craftData.buyVsCraft.divineRate),
        craftData && (craftData.divRate ?? craftData.divineRate ?? craftData.divineEx)
      )
    );
    const fallbackChaosRate = firstPositiveNum(
      extractChaosRateFromObj(optsObj, divRate),
      extractChaosRateFromObj(craftData && craftData.buyVsCraft, divRate),
      extractChaosRateFromObj(craftData, divRate)
    );
    const liveMarket = extractMarketInfo(livePriceResult, divRate, fallbackChaosRate);

    const actions = (craftData && Array.isArray(craftData.actions)) ? craftData.actions : [];
    const bestAct = pickBestCraftAction(actions);
    const bestActionLabelFromCraft = (bestAct && String(bestAct.label || bestAct.name || "").trim()) || "";

    const rawStepCost = resolveActionCostEx(bestAct, divRate);
    const rawHit = bestAct ? clampHitChance(bestAct.hitChancePct) : 0;
    const rawAttempts = bestAct ? computeExpectedAttempts(rawHit, bestAct, craftData) : 0;
    const rawExpectedHitCost = (rawStepCost != null && rawAttempts > 0) ? (rawStepCost * rawAttempts) : null;
    const rawEvDps = bestAct ? fin(bestAct.evDpsPct, 0) : 0;
    const rawEvEhp = bestAct ? fin(bestAct.evEhpPct, 0) : 0;

    // 1. Canonical Rust SSOT (`craftData.buyVsCraft`) — always authoritative for verdict code
    const be = (craftData && craftData.buyVsCraft && typeof craftData.buyVsCraft === "object")
      ? craftData.buyVsCraft
      : null;

    if (be && be.verdict) {
      const beCurMkt = (be.currentItemMarket && typeof be.currentItemMarket === "object") ? be.currentItemMarket : null;
      const beUpgMkt = (be.buyUpgradeComp && typeof be.buyUpgradeComp === "object") ? be.buyUpgradeComp : null;
      const beBestAct = (be.bestCraftAction && typeof be.bestCraftAction === "object") ? be.bestCraftAction : null;
      const beDivRate = resolveDivineRate(be.divRate || be.divineRate || divRate);
      const beMarketFair = firstPositiveNum(
        be.marketFairEx,
        be.currentMarketFairEx,
        be.marketCompEx,
        be.fairEx,
        beCurMkt && beCurMkt.fairEx,
        beCurMkt && beCurMkt.fastEx,
        beUpgMkt && beUpgMkt.costEx
      );
      const beHasMarket = Boolean(
        be.liveMarketUsed === true ||
        be.hasMarketComp === true ||
        (beMarketFair != null && beMarketFair > 0)
      );
      const liveIsFresherPreview = liveMarket.hasMarket && (
        !beHasMarket ||
        beMarketFair == null ||
        Math.abs(liveMarket.fairEx - beMarketFair) > 0.25
      );

      const verdict = normalizeVerdictCode(be.verdict);
      const meta = VERDICT_META[verdict] || VERDICT_META.HOLD_OR_CRAFT;
      const effBeAct = beBestAct || bestAct;
      const beDet = isDeterministicAction(effBeAct, craftData);
      const hitChancePct = (be.hitChancePct != null && Number.isFinite(Number(be.hitChancePct)))
        ? clampHitChance(be.hitChancePct)
        : (beBestAct && Number.isFinite(Number(beBestAct.hitChancePct)) ? clampHitChance(beBestAct.hitChancePct) : rawHit);
      const expectedAttempts = beDet
        ? 1
        : ((be.expectedAttempts != null && Number.isFinite(Number(be.expectedAttempts)) && Number(be.expectedAttempts) > 0)
          ? (hitChancePct > 0 ? Math.min(200, Math.max(1, Number(be.expectedAttempts))) : 0)
          : (hitChancePct > 0 ? computeExpectedAttempts(hitChancePct, effBeAct, craftData) : 0));
      const singleStepCostEx = firstPositiveNum(
        be.singleStepCostEx,
        be.craftStepCostEx,
        be.stepCostEx,
        beBestAct && beBestAct.costEx,
        rawStepCost
      );
      const expectedHitCostEx = expectedAttempts > 0
        ? firstPositiveNum(
          beDet ? singleStepCostEx : null,
          be.expectedHitCostEx,
          be.expectedCostEx,
          (singleStepCostEx != null ? (singleStepCostEx * expectedAttempts) : null),
          rawExpectedHitCost
        )
        : null;

      // Display-only preview merge while Rust refreshes the canonical verdict
      const marketFairEx = liveIsFresherPreview
        ? liveMarket.fairEx
        : (beMarketFair != null ? beMarketFair : (liveMarket.hasMarket ? liveMarket.fairEx : null));
      const hasMarketComp = marketFairEx != null && marketFairEx > 0;
      const bestActionLabel = String(
        be.bestActionLabel ||
        be.bestActionName ||
        (beBestAct && (beBestAct.name || beBestAct.label)) ||
        bestActionLabelFromCraft ||
        ""
      ).trim();
      const evDpsPct = be.evDpsPct != null && Number.isFinite(Number(be.evDpsPct))
        ? Number(be.evDpsPct)
        : (beBestAct && Number.isFinite(Number(beBestAct.evDpsPct)) ? Number(beBestAct.evDpsPct) : rawEvDps);
      const evEhpPct = be.evEhpPct != null && Number.isFinite(Number(be.evEhpPct))
        ? Number(be.evEhpPct)
        : (beBestAct && Number.isFinite(Number(beBestAct.evEhpPct)) ? Number(beBestAct.evEhpPct) : rawEvEhp);

      const headline = String(be.headline || "").trim() || buildFallbackHeadline(verdict, {
        singleStepCostEx,
        expectedHitCostEx,
        marketFairEx,
        hasMarketComp,
        hitChancePct,
        divRate: beDivRate
      });
      const rationale = String(be.rationale || be.reason || "").trim() || buildFallbackRationale(verdict, {
        bestActionLabel,
        singleStepCostEx,
        expectedHitCostEx,
        expectedAttempts,
        hitChancePct,
        evDpsPct,
        evEhpPct,
        marketFairEx,
        hasMarketComp,
        divRate: beDivRate,
        lockReason: craftData && craftData.lockReason
      });

      return {
        verdict,
        badgeLabel: String(be.badgeLabel || be.badge || "").trim() || meta.badgeLabel,
        badgeClass: meta.badgeClass,
        headline,
        rationale,
        singleStepCostEx,
        expectedHitCostEx,
        expectedAttempts,
        hitChancePct,
        evDpsPct,
        evEhpPct,
        marketFairEx,
        hasMarketComp,
        bestActionLabel,
        divineRate: beDivRate,
        confidence: String(
          (liveIsFresherPreview && liveMarket.confidence) ||
          (beCurMkt && beCurMkt.confidence) ||
          be.confidence ||
          liveMarket.confidence ||
          ""
        ).trim(),
        listingCount: (liveIsFresherPreview && liveMarket.listingCount > 0)
          ? liveMarket.listingCount
          : (Number.isFinite(Number(be.listingCount))
            ? Number(be.listingCount)
            : (beCurMkt && Number.isFinite(Number(beCurMkt.listingCount)) ? Number(beCurMkt.listingCount) : liveMarket.listingCount)),
        tradeUrl: String(
          (liveIsFresherPreview && liveMarket.tradeUrl) ||
          be.tradeUrl ||
          (beCurMkt && beCurMkt.tradeUrl) ||
          (beUpgMkt && beUpgMkt.tradeUrl) ||
          liveMarket.tradeUrl ||
          ""
        ).trim()
      };
    }

    // 2. Minimal fallback when Rust `buyVsCraft` is absent (locked item or pending backend verdict)
    const isLocked = Boolean(
      !craftData ||
      craftData.craftBlocked ||
      craftData.craftable === false ||
      craftData.corrupted ||
      craftData.doubleCorrupted ||
      craftData.sanctified ||
      craftData.mirrored ||
      craftData.lockReason
    );
    const verdict = isLocked ? "LOCKED_BUY" : "HOLD_OR_CRAFT";
    const meta = VERDICT_META[verdict];
    const marketFairEx = liveMarket.hasMarket ? liveMarket.fairEx : null;
    const hasMarketComp = marketFairEx != null && marketFairEx > 0;
    const info = {
      bestActionLabel: isLocked ? "" : bestActionLabelFromCraft,
      singleStepCostEx: isLocked ? null : rawStepCost,
      expectedHitCostEx: isLocked ? null : rawExpectedHitCost,
      expectedAttempts: isLocked ? 0 : rawAttempts,
      hitChancePct: isLocked ? 0 : rawHit,
      evDpsPct: isLocked ? 0 : rawEvDps,
      evEhpPct: isLocked ? 0 : rawEvEhp,
      marketFairEx,
      hasMarketComp,
      divRate,
      lockReason: craftData && craftData.lockReason
    };

    return {
      verdict,
      badgeLabel: meta.badgeLabel,
      badgeClass: meta.badgeClass,
      headline: buildFallbackHeadline(verdict, info),
      rationale: buildFallbackRationale(verdict, info),
      singleStepCostEx: info.singleStepCostEx,
      expectedHitCostEx: info.expectedHitCostEx,
      expectedAttempts: info.expectedAttempts,
      hitChancePct: info.hitChancePct,
      evDpsPct: info.evDpsPct,
      evEhpPct: info.evEhpPct,
      marketFairEx,
      hasMarketComp,
      bestActionLabel: info.bestActionLabel,
      divineRate: divRate,
      confidence: liveMarket.confidence,
      listingCount: liveMarket.listingCount,
      tradeUrl: liveMarket.tradeUrl
    };
  }

  function renderCardHtml(verdictObj, opts = {}) {
    if (!verdictObj || typeof verdictObj !== "object") return "";
    const divRate = resolveDivineRate(opts.divineRate || verdictObj.divineRate);
    const cls = verdictObj.badgeClass || "is-hold";
    const compactCls = opts.compact ? " is-compact" : "";

    const hasStep = verdictObj.singleStepCostEx != null && Number.isFinite(verdictObj.singleStepCostEx) && verdictObj.singleStepCostEx > 0;
    const hasHit = Number.isFinite(verdictObj.hitChancePct) && verdictObj.hitChancePct > 0;
    const stepVal = hasStep
      ? `${formatCost(verdictObj.singleStepCostEx, divRate)}${hasHit ? ` · ${Math.round(verdictObj.hitChancePct)}%` : ""}`
      : (hasHit ? `${Math.round(verdictObj.hitChancePct)}% hit` : (verdictObj.verdict === "LOCKED_BUY" ? "Locked" : "—"));

    const hasExp = verdictObj.expectedHitCostEx != null && Number.isFinite(verdictObj.expectedHitCostEx) && verdictObj.expectedHitCostEx > 0;
    const expVal = hasExp
      ? formatCost(verdictObj.expectedHitCostEx, divRate)
      : (verdictObj.expectedAttempts > 0 ? `~${fmtAttempts(verdictObj.expectedAttempts)} tries` : "—");

    const mktVal = verdictObj.hasMarketComp
      ? formatCost(verdictObj.marketFairEx, divRate)
      : "Unchecked";
    const mktMutedCls = verdictObj.hasMarketComp ? "" : " is-muted";

    const showFetch = opts.showFetchComp !== undefined ? Boolean(opts.showFetchComp) : !verdictObj.hasMarketComp;
    const showShop = Boolean(opts.showShopUpgrade);
    const loading = Boolean(opts.loading);
    const fetchLbl = loading
      ? (opts.loadingLabel || "Checking Market...")
      : (opts.fetchLabel || (verdictObj.hasMarketComp ? "Refresh Market Comp" : "Fetch Market Comp"));
    const shopLbl = opts.shopLabel || "Shop Upgrade";
    const errMsg = String(opts.errorMsg || "").trim();

    const btns = [];
    if (showFetch) {
      btns.push(`<button type="button" class="bvc-btn is-primary" data-action="fetch-comp" ${loading ? "disabled" : ""}>${escHtml(fetchLbl)}</button>`);
    }
    if (showShop) {
      btns.push(`<button type="button" class="bvc-btn is-sec" data-action="shop-upgrade">${escHtml(shopLbl)}</button>`);
    }

    const actionsHtml = btns.length
      ? `<div class="bvc-actions">${btns.join("")}</div>`
      : "";

    const errHtml = errMsg
      ? `<div class="bvc-err">${escHtml(errMsg)}</div>`
      : "";

    const mktTitle = verdictObj.hasMarketComp
      ? `Fair comp: ${mktVal}${verdictObj.listingCount ? ` (${verdictObj.listingCount} listings)` : ""}${verdictObj.confidence ? ` · ${verdictObj.confidence} conf.` : ""}`
      : "No live Trade 2 comp fetched yet (click to check)";

    return `<div class="bvc-card ${escHtml(cls)}${compactCls}">
      <div class="bvc-hdr">
        <span class="bvc-badge ${escHtml(cls)}">${escHtml(verdictObj.badgeLabel || "COMPARE")}</span>
        <div class="bvc-headline" title="${escHtml(verdictObj.headline || "")}">${escHtml(verdictObj.headline || "")}</div>
      </div>
      <div class="bvc-metrics">
        <div class="bvc-metric" title="${escHtml(verdictObj.bestActionLabel || "Best craft step")}">
          <span class="bvc-metric-lbl">Craft Step</span>
          <span class="bvc-metric-val num">${escHtml(stepVal)}</span>
        </div>
        <div class="bvc-metric" title="${verdictObj.expectedAttempts > 0 ? `Expected ~${fmtAttempts(verdictObj.expectedAttempts)} attempts at ${Math.round(verdictObj.hitChancePct || 0)}% hit` : "Expected cost to hit an upgrade"}">
          <span class="bvc-metric-lbl">Expected Hit</span>
          <span class="bvc-metric-val num">${escHtml(expVal)}</span>
        </div>
        <div class="bvc-metric" title="${escHtml(mktTitle)}">
          <span class="bvc-metric-lbl">Market Comp</span>
          <span class="bvc-metric-val num${mktMutedCls}">${escHtml(mktVal)}</span>
        </div>
      </div>
      ${verdictObj.rationale ? `<div class="bvc-rationale">${escHtml(verdictObj.rationale)}</div>` : ""}
      ${errHtml}
      ${actionsHtml}
    </div>`;
  }

  function renderMiniStripHtml(verdictObj, opts = {}) {
    if (!verdictObj || typeof verdictObj !== "object") return "";
    const cls = verdictObj.badgeClass || "is-hold";
    const lbl = verdictObj.badgeLabel || "CRAFT / COMPARE";
    const linkLbl = opts.linkLabel || "Craft Odds";
    return `<div class="bvc-mini-strip ${escHtml(cls)}">
      <div class="bvc-mini-left">
        <span class="bvc-mini-lbl">Buy vs. Craft:</span>
        <span class="bvc-badge ${escHtml(cls)}">${escHtml(lbl)}</span>
      </div>
      <button type="button" class="bvc-mini-link" data-action="open-craft-odds">${escHtml(linkLbl)}</button>
    </div>`;
  }

  const api = {
    computeVerdict: adaptBackendVerdict,
    adaptBackendVerdict,
    renderCardHtml,
    renderMiniStripHtml,
    formatCost,
    extractMarketInfo
  };

  if (typeof window !== "undefined") {
    window.OmenModules = window.OmenModules || {};
    window.OmenModules.buyVsCraft = api;
  }
  if (typeof module !== "undefined" && module.exports) {
    module.exports = api;
  }
})();
