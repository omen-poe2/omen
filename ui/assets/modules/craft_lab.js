/* ==========================================================================
   Omen — PoB2 Craft Lab & Build Crafting Notes
   ========================================================================== */
(() => {
  "use strict";
  window.OmenModules = window.OmenModules || {};

  window.OmenModules.createCraftLab = function createCraftLab(ctx) {
    let craftLabCache = { key: "", pendingKey: "", data: null, loading: false, error: "", errorKey: "" };
    let craftBvcCache = { key: "", pendingKey: "", buyVsCraft: null, currentMarket: null, loading: false, error: "", localSyncSig: "", localSyncSeq: 0 };
    let craftLabUi = {
      pool: "all",
      minIlvl: 0,
      tag: "",
      sort: "impact",
      actionSort: "ev",
      expandedActionId: "",
      expanded: new Set(),
      preview: null,
      previewLoadingId: ""
    };

    function getCraftLabTargetItem() {
      const effGear = ctx.getEffectiveGearMap();
      const st = ctx.state;
      const selSlot = ctx.selectedPaperdollSlot;
      if (st.lastEvaluated && st.lastEvaluated.raw) {
        const activeCmpSlot = (typeof ctx.getActiveCompareSlotName === "function") ? ctx.getActiveCompareSlotName() : "";
        const slKey = st.lastEvaluated._equippedSlotKey
          || st.lastEvaluated._targetSlotName
          || activeCmpSlot
          || selSlot
          || st.lastEvaluated.slot
          || null;
        return { item: st.lastEvaluated, slotName: slKey ? ctx.toPobSlotName(slKey) : null };
      }
      if (selSlot && effGear[selSlot] && effGear[selSlot].raw) {
        return { item: effGear[selSlot], slotName: ctx.toPobSlotName(selSlot) };
      }
      const firstKey = effGear.Weapon ? "Weapon" : Object.keys(effGear).find(k => effGear[k] && effGear[k].raw);
      if (firstKey) {
        return { item: effGear[firstKey], slotName: ctx.toPobSlotName(firstKey) };
      }
      return { item: null, slotName: null };
    }

    async function ensureCraftAnalysis(force = false) {
      const target = getCraftLabTargetItem();
      if (!target.item || !target.item.raw || !ctx.isLocalBridge) return;
      const eng = ctx.pobEngineStatus;
      if (!eng.ready) return;
      const key = `${eng.stateHash || "init"}|${target.slotName || ""}|${target.item.raw}`;
      if (!force && (craftLabCache.key === key || (craftLabCache.loading && craftLabCache.pendingKey === key))) return;
      craftLabCache.pendingKey = key;
      craftLabCache.loading = true;
      craftLabCache.error = "";
      craftLabCache.errorKey = "";
      renderCraftLabPane();
      try {
        const res = await (await ctx.apiFetch("/api/calc/craft-analysis", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({
            rawText: target.item.raw,
            slotName: target.slotName || undefined,
            mode: "full"
          })
        })).json();
        if (craftLabCache.pendingKey !== key) return;
        if (res && res.ok) {
          craftLabCache.key = key;
          craftLabCache.data = res;
          craftLabCache.error = "";
          craftLabCache.errorKey = "";
          craftLabUi.preview = null;
        } else {
          craftLabCache.error = (res && res.error) || "Could not analyze craft pool for this item.";
          craftLabCache.errorKey = key;
        }
      } catch (err) {
        if (craftLabCache.pendingKey === key) {
          craftLabCache.error = `Craft analysis error: ${err}`;
          craftLabCache.errorKey = key;
        }
      } finally {
        if (craftLabCache.pendingKey === key) {
          craftLabCache.loading = false;
          renderCraftLabPane();
        }
      }
    }

    async function syncBuyVsCraftWithLocalMarket(target, expectedKey, mkt, rawLiveMarket, syncSig) {
      if (!target || !target.item || !target.item.raw || !ctx.isLocalBridge || !mkt || !(mkt.fairEx > 0)) return;
      if (craftBvcCache.loading || craftBvcCache.localSyncSig === syncSig) return;
      craftBvcCache.localSyncSig = syncSig;
      const mySeq = ++craftBvcCache.localSyncSeq;
      try {
        const payload = {
          rawText: target.item.raw,
          slotName: target.slotName || undefined,
          mode: "full",
          includeUpgradeComp: false,
          currentMarketFairEx: mkt.fairEx
        };
        if (mkt.fastEx != null && mkt.fastEx > 0) payload.currentMarketFastEx = mkt.fastEx;
        if (mkt.highEx != null && mkt.highEx > 0) payload.currentMarketHighEx = mkt.highEx;
        if (mkt.confidence) payload.currentMarketConfidence = mkt.confidence;
        if (mkt.listingCount > 0) payload.currentMarketListingCount = mkt.listingCount;
        if (mkt.tradeUrl) payload.currentMarketTradeUrl = mkt.tradeUrl;

        const res = await (await ctx.apiFetch("/api/calc/buy-vs-craft", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify(payload)
        })).json();
        if (mySeq !== craftBvcCache.localSyncSeq || craftLabCache.key !== expectedKey) return;
        if (res && res.ok && (res.buyVsCraft || (res.craft && res.craft.buyVsCraft))) {
          craftBvcCache.key = expectedKey;
          craftBvcCache.buyVsCraft = res.buyVsCraft || (res.craft && res.craft.buyVsCraft) || null;
          craftBvcCache.currentMarket = res.currentMarket || res.market || rawLiveMarket || null;
          craftBvcCache.error = "";
          renderCraftLabPane();
        }
      } catch (_) {
        if (mySeq === craftBvcCache.localSyncSeq) craftBvcCache.localSyncSig = "";
      }
    }

    async function triggerBuyVsCraftMarketCheck(target, expectedKey) {
      if (!target || !target.item || !target.item.raw || !ctx.isLocalBridge || craftBvcCache.loading) return;
      craftBvcCache.pendingKey = expectedKey;
      craftBvcCache.key = expectedKey;
      craftBvcCache.localSyncSig = "";
      craftBvcCache.localSyncSeq++;
      craftBvcCache.loading = true;
      craftBvcCache.error = "";
      renderCraftLabPane();
      try {
        const res = await (await ctx.apiFetch("/api/calc/buy-vs-craft", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({
            rawText: target.item.raw,
            slotName: target.slotName || undefined,
            mode: "full",
            includeUpgradeComp: false
          })
        })).json();
        if (craftBvcCache.pendingKey !== expectedKey) return;
        if (res && res.ok) {
          craftBvcCache.key = expectedKey;
          craftBvcCache.buyVsCraft = res.buyVsCraft || (res.craft && res.craft.buyVsCraft) || null;
          craftBvcCache.currentMarket = res.currentMarket || res.market || res.livePrice || null;
          if (!craftBvcCache.currentMarket && (res.marketError || res.rateLimited)) {
            const rateTxt = (res.rateLimited && res.retryAfterSec) ? ` (retry in ${res.retryAfterSec}s)` : "";
            craftBvcCache.error = `${res.marketError || "Live Trade 2 market comp unavailable"}${rateTxt}`;
          } else {
            craftBvcCache.error = "";
            if (typeof ctx.showToast === "function") {
              const bvc = craftBvcCache.buyVsCraft;
              const mkt = craftBvcCache.currentMarket;
              const bvcMod = window.OmenModules && window.OmenModules.buyVsCraft;
              const fairEx = (bvc && (bvc.marketFairEx || (bvc.currentItemMarket && bvc.currentItemMarket.fairEx)))
                || (mkt && (mkt.fairEx || mkt.medianEx || mkt.fastEx))
                || null;
              const pxTxt = (bvcMod && fairEx) ? ` (${bvcMod.formatCost(fairEx, ctx.liveDivinePrice)})` : "";
              ctx.showToast(`Buy vs. Craft market comp updated${pxTxt}`);
            }
          }
        } else {
          const rateTxt = (res && res.rateLimited && res.retryAfterSec) ? ` (retry in ${res.retryAfterSec}s)` : "";
          craftBvcCache.error = `${(res && res.error) || "Live Trade 2 market comp unavailable"}${rateTxt}`;
        }
      } catch (err) {
        if (craftBvcCache.pendingKey === expectedKey) {
          craftBvcCache.error = `Market comp lookup failed: ${err && err.message ? err.message : err}`;
        }
      } finally {
        if (craftBvcCache.pendingKey === expectedKey) {
          craftBvcCache.loading = false;
          renderCraftLabPane();
        }
      }
    }

    function normalizeMarketShopperSlot(slotName) {
      const raw = String(slotName || "").trim();
      if (!raw) return "";
      if (/^jewel/i.test(raw)) return "Jewel";
      if (/^flask\s*1$/i.test(raw)) return "Flask 1";
      if (/^flask\s*2$/i.test(raw)) return "Flask 2";
      if (/^charm\s*([1-3])$/i.test(raw)) return `Charm ${raw.match(/([1-3])/)[1]}`;
      if (/^charms?$/i.test(raw)) return "Charm 1";
      if (/^weapon\s*1\s*swap$/i.test(raw)) return "Weapon 1 Swap";
      if (/^weapon\s*2\s*swap$/i.test(raw)) return "Weapon 2 Swap";
      const uiKey = (ctx.UI_SLOT_FROM_POB && ctx.UI_SLOT_FROM_POB[raw]) || raw;
      const pobSlot = (typeof ctx.toPobSlotName === "function") ? ctx.toPobSlotName(uiKey) : raw;
      if (/^ring$/i.test(pobSlot)) return "Ring 1";
      if (/^onehandweapon$/i.test(pobSlot)) return "Weapon 1";
      if (/^flask$/i.test(pobSlot)) return "Flask 1";
      return pobSlot || raw;
    }

    function openMarketUpgradeShopper(slotName) {
      const targetSlot = slotName || (getCraftLabTargetItem().slotName);
      const normSlot = normalizeMarketShopperSlot(targetSlot);
      if (normSlot && typeof ctx.setMarketScanSlot === "function") {
        ctx.setMarketScanSlot(normSlot);
      }
      const advCard = document.getElementById("upgradeAdvisorCard");
      if (!advCard) return;
      const marketTabBtn = advCard.querySelector('[data-adv-view="market"], [data-adv-tab="market"], [data-tab="market"]');
      if (marketTabBtn) {
        marketTabBtn.click();
      } else if (ctx.state && typeof ctx.renderUpgradeAdvisor === "function") {
        ctx.state.advisorView = "market";
        if (typeof ctx.saveState === "function") ctx.saveState();
        ctx.renderUpgradeAdvisor(typeof ctx.computeGearSummary === "function" ? ctx.computeGearSummary() : undefined);
      }
      advCard.scrollIntoView({ behavior: "smooth", block: "start" });
    }

    async function triggerCraftPreviewSlam(modId, modText) {
      const target = getCraftLabTargetItem();
      if (!target.item || !target.item.raw || !ctx.isLocalBridge) return;
      craftLabUi.previewLoadingId = modId || modText;
      renderCraftLabPane();
      try {
        const res = await (await ctx.apiFetch("/api/calc/craft-preview", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({
            rawText: target.item.raw,
            slotName: target.slotName || undefined,
            modId: modId || "",
            modText: modText || ""
          })
        })).json();
        craftLabUi.preview = res && res.ok ? res : { ok: false, error: (res && res.error) || "Preview unavailable" };
      } catch (err) {
        craftLabUi.preview = { ok: false, error: `Preview failed: ${err}` };
      } finally {
        craftLabUi.previewLoadingId = "";
        renderCraftLabPane();
      }
    }

    function renderCraftLabPane() {
      const root = document.getElementById("craftLabRoot");
      if (!root) return;
      const target = getCraftLabTargetItem();
      if (!target.item || !target.item.raw) {
        root.innerHTML = `<div class="subbox muted" style="text-align:center;padding:20px 14px;">
          Hover any craftable item in PoE 2 and press <b style="color:var(--gold-bright);">Ctrl+D</b> / <b style="color:var(--gold-bright);">Ctrl+Alt+C</b>, or click any equipped Paperdoll slot on the left to open the <b>PoB2 Craft Lab</b>.
        </div>`;
        return;
      }
      if (target.item.unidentified || /^Unidentified$/im.test(target.item.raw || "")) {
        root.innerHTML = `<div class="pob-caution-box" style="margin:6px 0;">
          ${ctx.ico("warn")} <span><b>UNIDENTIFIED</b> — Identify this item in-game with a Scroll of Wisdom or The Hooded One before analyzing craft odds.</span>
        </div>`;
        return;
      }

      const eng = ctx.pobEngineStatus;
      const expectedKey = `${eng.stateHash || "init"}|${target.slotName || ""}|${target.item.raw}`;
      if (!eng.ready) {
        root.innerHTML = `<div class="subbox muted" style="padding:14px;">Waiting for embedded Path of Building 2 engine to boot before analyzing <b>${ctx.escHtml(target.item.displayName)}</b>…</div>`;
        return;
      }
      const hasErrorForCurrent = Boolean(craftLabCache.error && craftLabCache.errorKey === expectedKey);
      if (craftLabCache.key !== expectedKey && !craftLabCache.loading && !hasErrorForCurrent) {
        ensureCraftAnalysis(false);
      }
      if (craftLabCache.loading) {
        root.innerHTML = `<div style="display:flex;flex-direction:column;gap:8px;padding:4px 0;" aria-busy="true">
          <div class="dim" style="font-size:11px;">Simulating PoB2 Craft Pool for <b style="color:var(--gold-bright);">${ctx.escHtml(target.item.displayName)}</b>…</div>
          ${ctx.renderSkeletonRows(4, "omen-skeleton-row")}
        </div>`;
        return;
      }
      if (hasErrorForCurrent && (!craftLabCache.data || craftLabCache.key !== expectedKey)) {
        root.innerHTML = `<div class="subbox" style="border-color:var(--crimson,#c24b4b);padding:12px;">
          <div style="color:#f87171;font-weight:600;">${ctx.escHtml(craftLabCache.error)}</div>
          <button id="craftLabRetryBtn" type="button" class="btn btn-sm mt-8">Retry Craft Analysis</button>
        </div>`;
        const rb = document.getElementById("craftLabRetryBtn");
        if (rb) rb.onclick = () => ensureCraftAnalysis(true);
        return;
      }

      const d = craftLabCache.data;
      if (!d) return;

      const isWeighted = String(d.weightMode || "").toLowerCase() === "weighted";
      const weightBadge = isWeighted
        ? `<span class="craft-badge-weighted" title="True community spawn weights loaded (${ctx.escHtml(d.weightSource || "craft_weights.json")})">Weighted Odds</span>`
        : `<span class="craft-badge-est" title="PoB2 client data masks spawn weights to {0,1} — showing transparent equal-share pool estimates">Est. Pool</span>`;

      const flags = [];
      if (d.hasFractured) flags.push(`<span class="pill pill-amber pill-xs">Fractured</span>`);
      if (d.desecrated) flags.push(`<span class="pill pill-blue pill-xs">${d.hasUnrevealedDesecrated ? "Unrevealed Desecrated" : "Desecrated"}</span>`);
      if (d.hasBloodmarked) flags.push(`<span class="pill pill-red pill-xs">Bloodmarked</span>`);
      if (d.corrupted || d.doubleCorrupted) flags.push(`<span class="pill pill-red pill-xs">${d.doubleCorrupted ? "Twice Corrupted" : "Corrupted"}</span>`);
      if (d.sanctified) flags.push(`<span class="pill pill-red pill-xs">Sanctified</span>`);
      if (d.mirrored) flags.push(`<span class="pill pill-red pill-xs">Mirrored</span>`);
      if (d.inferredAffixes) flags.push(`<span class="pill pill-xs" title="Use Ctrl+Alt+C in PoE 2 for exact tier headers">Inferred (Ctrl+C)</span>`);
      if (d.whittlingUncertain) flags.push(`<span class="pill pill-amber pill-xs" title="One or more mods lacked exact ilvl tier headers — copy with Ctrl+Alt+C in PoE 2 before using Omen of Whittling">Whittling Uncertain</span>`);

      const wh = d.whittlingTarget;
      const isWhUncertain = Boolean(d.whittlingUncertain);
      let whHtml = "";
      if (wh) {
        whHtml = `
          <div class="craft-whittle-strip ${wh.brickWarning ? "is-brick" : ""}">
            <div style="display:flex;align-items:center;justify-content:space-between;gap:6px;flex-wrap:wrap;font-size:11px;">
              <div>
                <b style="color:${wh.brickWarning ? "var(--crimson-bright)" : "var(--gold-bright)"};">${ctx.ico("scissors")} Whittling Target:</b>
                <span>${ctx.escHtml(wh.text || wh.name || wh.modId)}</span>
                <span class="dim num"> (ilvl ${wh.level}${wh.tiedCount > 1 ? ` · ${wh.tiedCount}-way tie` : ""})</span>
              </div>
              <div style="display:flex;align-items:center;gap:4px;flex-wrap:wrap;">
                ${wh.brickWarning
                  ? `<span class="pill pill-red pill-xs" title="${ctx.escHtml(wh.brickReason || "Erasing this mod loses >3% DPS/eHP!")}">${ctx.ico("warn")} BRICK WARNING (${ctx.fmtPobPct(-(wh.dpsLossPct || 0))} DPS)</span>`
                  : `<span class="pill pill-green pill-xs">Safe to Whittle</span>`}
                ${isWhUncertain ? `<span class="pill pill-amber pill-xs" title="One or more mods lacked exact ilvl tier headers — copy with Ctrl+Alt+C in PoE 2 before using Omen of Whittling">${ctx.ico("warn")} Target Uncertain</span>` : ""}
              </div>
            </div>
            ${wh.brickWarning && wh.brickReason ? `<div class="dim" style="font-size:10.5px;color:var(--crimson-bright);margin-top:2px;">${ctx.escHtml(wh.brickReason)}</div>` : ""}
            ${isWhUncertain ? `<div class="dim" style="font-size:10.5px;color:var(--amber, #d49842);margin-top:3px;">${ctx.ico("warn")} Mod ilvls are partially inferred — copy this item with <b>Ctrl+Alt+C</b> in PoE 2 before using Omen of Whittling.</div>` : ""}
          </div>
        `;
      } else if (isWhUncertain) {
        whHtml = `
          <div class="craft-whittle-strip" style="border-top-color:rgba(212, 152, 66, 0.42);">
            <div style="display:flex;align-items:center;gap:6px;flex-wrap:wrap;font-size:11px;color:var(--amber, #d49842);">
              ${ctx.ico("warn")} <b>Whittling target uncertain</b> — one or more mods lacked exact tier ilvls. Copy this item with <b>Ctrl+Alt+C</b> in PoE 2 before using Omen of Whittling.
            </div>
          </div>
        `;
      }

      const bpList = Array.isArray(d.ilvlBreakpoints) ? d.ilvlBreakpoints.slice(0, 3) : [];
      const bpHtml = bpList.length ? `
        <div style="display:flex;gap:5px;flex-wrap:wrap;margin-top:6px;">
          ${bpList.map(bp => `<span class="pill pill-amber pill-xs" title="${ctx.escHtml(bp.text || bp.summary)}">ilvl ${bp.level}: ${ctx.escHtml(bp.summary || bp.affix || bp.group)}</span>`).join("")}
        </div>
      ` : "";

      const headerHtml = `
        <div class="craft-header-strip">
          <div style="display:flex;align-items:center;justify-content:space-between;gap:8px;flex-wrap:wrap;width:100%;">
            <div style="min-width:0;">
              <div style="font-weight:700;color:var(--gold-bright);font-size:13px;">${ctx.escHtml(d.baseName || target.item.displayName)} <span class="dim num" style="font-weight:500;font-size:11.5px;">· ilvl ${d.itemLevel || target.item.ilvl || "?"}</span></div>
              <div style="display:flex;gap:5px;flex-wrap:wrap;align-items:center;margin-top:4px;">
                <span class="pill pill-blue pill-xs num">${d.prefixCount}/${d.maxPrefixes}P · ${d.suffixCount}/${d.maxSuffixes}S</span>
                <span class="pill ${(d.openPrefixes + d.openSuffixes) > 0 ? "pill-green" : "pill-xs"} pill-xs num">${d.openPrefixes}P / ${d.openSuffixes}S Open</span>
                ${weightBadge}
                ${flags.join("")}
              </div>
            </div>
            <div style="display:flex;gap:5px;align-items:center;">
              <button id="craftLabOpenStudioBtn" type="button" class="btn btn-sm btn-brass" title="Open this item in Tab 5 Craft Studio (full Emulator, Goal Calculator &amp; Simulator)">Craft Studio</button>
              <button id="craftLabOpenCoeBtn" type="button" class="btn btn-sm btn-ghost" title="Open this item in Craft of Exile PoE 2 Beta (official ?game=poe2&eimport= handoff)">CoE 2 ↗</button>
              <button id="craftLabRefreshBtn" type="button" class="btn btn-sm btn-ghost" title="Re-run PoB2 Craft Lab (${d.elapsedMs || 0}ms)">${ctx.ico("refresh")} ${d.elapsedMs ? `${d.elapsedMs}ms` : "Refresh"}</button>
            </div>
          </div>
          ${d.lockReason ? `<div class="mt-8" style="font-size:11.5px;color:var(--crimson-bright);width:100%;"><b>Locked:</b> ${ctx.escHtml(d.lockReason)}</div>` : ""}
          ${whHtml}
          ${bpHtml ? `<div style="width:100%;">${bpHtml}</div>` : ""}
        </div>
      `;

      // Buy vs. Craft Verdict Card (pairs craft pool EV with cached Trade 2 comp or explicit check)
      const bvcMod = window.OmenModules && window.OmenModules.buyVsCraft;
      const bvcMatch = craftBvcCache.key === expectedKey;
      const inspLive = ctx.pobInspectorLiveListings;
      const lastEval = ctx.state && ctx.state.lastEvaluated;
      const inspMatchesCurrent = Boolean(
        inspLive &&
        inspLive.ok &&
        lastEval &&
        lastEval.raw &&
        target.item &&
        target.item.raw === lastEval.raw
      );
      const pairedMarket = (bvcMatch && craftBvcCache.currentMarket)
        ? craftBvcCache.currentMarket
        : (inspMatchesCurrent ? inspLive : null);
      const craftForBvc = (bvcMatch && craftBvcCache.buyVsCraft)
        ? { ...d, buyVsCraft: craftBvcCache.buyVsCraft }
        : d;
      const divRate = (Number.isFinite(Number(ctx.liveDivinePrice)) && Number(ctx.liveDivinePrice) > 1)
        ? Number(ctx.liveDivinePrice)
        : 300;
      if (inspMatchesCurrent && bvcMod && typeof bvcMod.extractMarketInfo === "function" && !(bvcMatch && craftBvcCache.currentMarket)) {
        const inspMkt = bvcMod.extractMarketInfo(inspLive, divRate);
        if (inspMkt.hasMarket && inspMkt.fairEx > 0) {
          const syncSig = `${expectedKey}|${inspMkt.fairEx.toFixed(2)}|${inspMkt.fastEx != null ? inspMkt.fastEx.toFixed(2) : ""}|${inspMkt.highEx != null ? inspMkt.highEx.toFixed(2) : ""}|${inspMkt.listingCount}`;
          if (craftBvcCache.localSyncSig !== syncSig && !craftBvcCache.loading) {
            syncBuyVsCraftWithLocalMarket(target, expectedKey, inspMkt, inspLive, syncSig);
          }
        }
      }
      const bvcVerdict = bvcMod ? bvcMod.computeVerdict(craftForBvc, pairedMarket, divRate) : null;
      const bvcCardHtml = bvcVerdict
        ? `<div id="craftLabBuyVsCraftCard" class="mt-8">${bvcMod.renderCardHtml(bvcVerdict, {
          divineRate: divRate,
          showFetchComp: true,
          fetchLabel: bvcVerdict.hasMarketComp ? "Refresh Market Comp (Buy vs. Craft)" : "Check Market Comp (Buy vs. Craft)",
          loading: bvcMatch && craftBvcCache.loading,
          loadingLabel: "Checking Market Comp...",
          showShopUpgrade: true,
          shopLabel: "Shop Better on Market",
          errorMsg: bvcMatch ? craftBvcCache.error : ""
        })}</div>`
        : "";

      // Slam Preview Banner
      let previewHtml = "";
      if (craftLabUi.preview) {
        const pv = craftLabUi.preview;
        if (pv.ok) {
          previewHtml = `
            <div class="craft-preview-banner">
              <div style="display:flex;justify-content:space-between;align-items:center;gap:6px;flex-wrap:wrap;width:100%;">
                <div style="font-size:11.5px;"><b style="color:#8bbef0;">Simulated Slam Preview:</b> ${ctx.escHtml(pv.modText || pv.modId)}</div>
                <button id="craftPreviewCloseBtn" type="button" class="btn btn-icon btn-ghost" style="width:20px;height:20px;font-size:12px;">×</button>
              </div>
              <div style="display:flex;gap:6px;flex-wrap:wrap;margin-top:4px;">
                <span class="pob-delta-chip ${pv.deltaDpsPct >= 0 ? "pos" : "neg"} num">${ctx.fmtPobPct(pv.deltaDpsPct)} Clear DPS</span>
                ${pv.deltaBossDpsPct != null ? `<span class="pob-delta-chip ${pv.deltaBossDpsPct >= 0 ? "pos" : "neg"} num">${ctx.fmtPobPct(pv.deltaBossDpsPct)} Boss DPS</span>` : ""}
                <span class="pob-delta-chip ${pv.deltaEhpPct >= 0 ? "pos" : "neg"} num">${ctx.fmtPobPct(pv.deltaEhpPct)} eHP</span>
                <span class="pob-delta-chip num">Net Mana ${pv.newManaNet >= 0 ? "+" : ""}${Number(pv.newManaNet || 0).toFixed(1)}/s</span>
              </div>
            </div>
          `;
        } else {
          previewHtml = `<div class="subbox mt-8" style="border-color:var(--crimson);color:var(--crimson-bright);font-size:11.5px;">${ctx.escHtml(pv.error || "Slam preview failed")}</div>`;
        }
      }

      // 2. Craft Strategy Leaderboard (with EV/Ex | Raw EV | Hit% sort, Div+Ex cost, and hover/expand priceBreakdown!)
      const actionSort = craftLabUi.actionSort || "ev";
      const actions = Array.isArray(d.actions) ? [...d.actions] : [];
      if (actionSort === "ev_ex") {
        actions.sort((a, b) => Number(b.evPerExalt ?? -1e9) - Number(a.evPerExalt ?? -1e9) || Number(b.evScore || 0) - Number(a.evScore || 0));
      } else if (actionSort === "hit") {
        actions.sort((a, b) => Number(b.hitChancePct || 0) - Number(a.hitChancePct || 0) || Number(b.evScore || 0) - Number(a.evScore || 0));
      } else {
        actions.sort((a, b) => Number(b.evScore || 0) - Number(a.evScore || 0));
      }
      const leaderboardHtml = actions.length ? `
        <div class="mt-8">
          <div class="subbox-hdr" style="margin-bottom:5px;flex-wrap:wrap;gap:6px;">
            <b style="font-size:11.5px;color:var(--gold-bright);">PoB2 Craft Strategy Leaderboard (${actions.length})</b>
            <div class="seg-group" role="group" aria-label="Sort Craft Strategies">
              <button type="button" class="seg-btn ${actionSort === "ev_ex" ? "active" : ""}" data-cact-sort="ev_ex" style="padding:1px 7px;font-size:10px;">EV/Ex</button>
              <button type="button" class="seg-btn ${actionSort === "ev" ? "active" : ""}" data-cact-sort="ev" style="padding:1px 7px;font-size:10px;">Raw EV</button>
              <button type="button" class="seg-btn ${actionSort === "hit" ? "active" : ""}" data-cact-sort="hit" style="padding:1px 7px;font-size:10px;">Hit%</button>
            </div>
          </div>
          <div class="craft-leaderboard" style="max-height:260px;overflow-y:auto;">
            <div class="craft-lb-grid craft-lb-hdr" style="padding:2px 10px;font-size:10px;text-transform:uppercase;letter-spacing:.05em;color:var(--muted);">
              <span>Action</span><span style="text-align:right;">E[ΔDPS]</span><span style="text-align:right;">E[ΔeHP]</span><span style="text-align:right;">Hit %</span><span style="text-align:right;">Cost</span><span style="text-align:right;">EV/Ex</span>
            </div>
            ${actions.map((act, idx) => {
              const actKey = String(act.id || act.name || idx);
              const isExp = craftLabUi.expandedActionId === actKey;
              const breakdownLines = Array.isArray(act.priceBreakdown)
                ? act.priceBreakdown.map(String)
                : (act.priceBreakdown && typeof act.priceBreakdown === "object"
                  ? Object.entries(act.priceBreakdown).map(([k, v]) => `${k}: ${v}`)
                  : []);
              const hitsSummary = (Array.isArray(act.topHits) && act.topHits.length)
                ? act.topHits.slice(0, 3).map(h => `${h.text} (${ctx.fmtPobPct(h.deltaDpsPct)} DPS, ${Number(h.oddsPct || 0).toFixed(1)}%)`).join(" | ")
                : (act.warning || "");
              const px = ctx.formatExDivPrice(act.costEx, act.costDiv);
              const costTxt = px.short || "—";
              const tipParts = [];
              if (px.full) tipParts.push(`Cost: ${px.full}`);
              if (breakdownLines.length) tipParts.push(`Breakdown: ${breakdownLines.join(" + ")}`);
              if (hitsSummary) tipParts.push(`Top Hits: ${hitsSummary}`);
              const rowTip = tipParts.join(" — ");
              const evExTxt = act.evPerExalt != null ? `${act.evPerExalt >= 0 ? "+" : ""}${Number(act.evPerExalt).toFixed(2)}` : "—";
              const hasDetail = breakdownLines.length > 0 || (Array.isArray(act.topHits) && act.topHits.length > 0);
              return `<div class="craft-action-row craft-lb-grid ${idx === 0 ? "is-best" : (act.brickWarning ? "is-brick" : "")}" data-cact-id="${ctx.escHtml(actKey)}" style="cursor:${hasDetail ? "pointer" : "default"};" title="${ctx.escHtml(rowTip)}">
                <div style="min-width:0;">
                  <div style="font-weight:600;color:${idx === 0 ? "var(--gold-bright)" : "var(--text)"};white-space:nowrap;overflow:hidden;text-overflow:ellipsis;">${idx === 0 ? `${ctx.ico("star")} ` : ""}${ctx.escHtml(act.name)}${hasDetail ? ` <span class="dim" style="font-size:9.5px;">${isExp ? "▴" : "▾"}</span>` : ""}</div>
                  ${act.warning ? `<div class="dim" style="font-size:9.5px;color:${act.brickWarning ? "var(--crimson-bright)" : "var(--gold-bright)"};white-space:nowrap;overflow:hidden;text-overflow:ellipsis;">${ctx.escHtml(act.warning)}</div>` : ""}
                </div>
                <span class="num" style="text-align:right;font-weight:600;color:${act.evDpsPct > 0.05 ? "#48a870" : (act.evDpsPct < -0.05 ? "#c94a4a" : "var(--text-2)")};">${ctx.fmtPobPct(act.evDpsPct)}</span>
                <span class="num" style="text-align:right;color:${act.evEhpPct > 0.05 ? "#5b9ee6" : (act.evEhpPct < -0.05 ? "#c94a4a" : "var(--text-2)")};">${ctx.fmtPobPct(act.evEhpPct)}</span>
                <span class="num" style="text-align:right;color:var(--text-2);">${Math.round(Number(act.hitChancePct || 0))}%</span>
                <span class="num" style="text-align:right;color:var(--gold);" title="${ctx.escHtml(px.full || "")}">${ctx.escHtml(costTxt)}</span>
                <span class="num" style="text-align:right;font-weight:600;color:${(act.evPerExalt || 0) > 0 ? "#34d399" : "var(--muted)"};">${ctx.escHtml(evExTxt)}</span>
              </div>
              ${isExp && hasDetail ? `<div class="craft-action-detail">
                ${breakdownLines.length ? `<div><b style="color:var(--gold-bright);">Cost Breakdown:</b> ${ctx.escHtml(breakdownLines.join(" · "))}${px.full ? ` <span class="dim num">(Total: ${ctx.escHtml(px.full)})</span>` : ""}</div>` : ""}
                ${Array.isArray(act.topHits) && act.topHits.length ? `<div><b style="color:#8bbef0;">Top Hits:</b> ${act.topHits.slice(0, 3).map(h => `${ctx.escHtml(h.text)} <span class="num">(${ctx.fmtPobPct(h.deltaDpsPct)} DPS, ${Number(h.oddsPct || 0).toFixed(1)}%)</span>`).join(" · ")}</div>` : ""}
              </div>` : ""}`;
            }).join("")}
          </div>
        </div>
      ` : "";

      // 3. Interactive "What Can Still Roll?" Pool Explorer (incl. Essences, Bloodvials & Jewel Liquid Emotions!)
      const allGroups = Array.isArray(d.groups) ? d.groups : [];
      const corruptedGroups = Array.isArray(d.corruptedPool) ? d.corruptedPool : [];
      const essences = Array.isArray(d.essences) ? d.essences : [];
      const bloodvials = Array.isArray(d.bloodvials) ? d.bloodvials : [];
      const emotions = Array.isArray(d.emotions) ? d.emotions : [];
      const existingTagSet = new Set((d.existingModTags || []).map(t => String(t).toLowerCase()));

      const pCnt = allGroups.filter(g => g.kind === "Prefix" && g.pool === "normal").length;
      const sCnt = allGroups.filter(g => g.kind === "Suffix" && g.pool === "normal").length;
      const desCnt = allGroups.filter(g => g.pool === "desecrated").length;
      const bmCnt = allGroups.filter(g => g.pool === "bloodmarked").length;

      const allTagCounts = new Map();
      for (const g of allGroups) {
        for (const tg of (g.modTags || [])) {
          const k = String(tg);
          allTagCounts.set(k, (allTagCounts.get(k) || 0) + 1);
        }
      }
      const topTags = [...allTagCounts.entries()]
        .sort((a, b) => ((existingTagSet.has(b[0].toLowerCase()) ? 1 : 0) - (existingTagSet.has(a[0].toLowerCase()) ? 1 : 0)) || b[1] - a[1])
        .slice(0, 12);

      const poolFilter = craftLabUi.pool || "all";
      const minIlvl = Number(craftLabUi.minIlvl || 0);
      const selTag = craftLabUi.tag || "";
      const sortBy = craftLabUi.sort || "impact";

      let explorerBodyHtml = "";
      if (poolFilter === "essence") {
        explorerBodyHtml = essences.length ? essences.map(es => {
          const px = ctx.formatExDivPrice(es.costEx, es.costDiv);
          return `<div class="subbox" style="padding:7px 9px;display:flex;justify-content:space-between;align-items:center;gap:8px;flex-wrap:wrap;font-size:11.5px;">
            <div style="min-width:0;flex:1 1 180px;">
              <b style="color:var(--gold-bright);">${ctx.escHtml(es.name || "Essence")}</b>
              <div class="dim" style="font-size:10.5px;">${ctx.escHtml(es.modText || es.text || "")}</div>
            </div>
            <div style="display:flex;gap:5px;align-items:center;flex-wrap:wrap;flex-shrink:0;">
              ${es.evDpsPct != null ? `<span class="pill ${es.evDpsPct >= 0 ? "pill-green" : "pill-red"} pill-xs num">${ctx.fmtPobPct(es.evDpsPct)} DPS</span>` : ""}
              ${px.short ? `<span class="pill pill-amber pill-xs num" title="${ctx.escHtml(px.full)}">${ctx.escHtml(px.short)}</span>` : ""}
              <button type="button" class="btn btn-sm btn-ghost craft-preview-btn" data-mod-id="${ctx.escHtml(es.modId || "")}" data-mod-text="${ctx.escHtml(es.modText || es.text || "")}">Preview Slam</button>
            </div>
          </div>`;
        }).join("") : `<div class="dim" style="font-size:11.5px;padding:8px;">No eligible Essences for this item state.</div>`;
      } else if (poolFilter === "emotions") {
        explorerBodyHtml = emotions.length ? emotions.map(em => {
          const px = ctx.formatExDivPrice(em.costEx, em.costDiv);
          const dpsP = em.deltaDpsPct != null ? em.deltaDpsPct : em.evDpsPct;
          const ehpP = em.deltaEhpPct != null ? em.deltaEhpPct : em.evEhpPct;
          return `<div class="subbox" style="padding:7px 9px;display:flex;justify-content:space-between;align-items:center;gap:8px;flex-wrap:wrap;font-size:11.5px;">
            <div style="min-width:0;flex:1 1 180px;">
              <div style="display:flex;align-items:center;gap:5px;flex-wrap:wrap;">
                ${ctx.renderEmotionChipHtml(em.name || "Emotion")}
                ${em.kind ? `<span class="pill pill-xs">${ctx.escHtml(em.kind)}</span>` : ""}
                ${em.tierLevel ? `<span class="dim num" style="font-size:10px;">ilvl ${em.tierLevel}</span>` : ""}
              </div>
              <div class="dim" style="font-size:10.5px;margin-top:3px;">${ctx.escHtml(em.modText || em.text || "")}</div>
            </div>
            <div style="display:flex;gap:5px;align-items:center;flex-wrap:wrap;flex-shrink:0;">
              ${dpsP != null && Math.abs(dpsP) >= 0.05 ? `<span class="pill ${dpsP >= 0 ? "pill-green" : "pill-red"} pill-xs num">${ctx.fmtPobPct(dpsP)} DPS</span>` : ""}
              ${ehpP != null && Math.abs(ehpP) >= 0.05 ? `<span class="pill ${ehpP >= 0 ? "pill-blue" : "pill-red"} pill-xs num">${ctx.fmtPobPct(ehpP)} eHP</span>` : ""}
              ${px.short ? `<span class="pill pill-amber pill-xs num" title="${ctx.escHtml(px.full)}">${ctx.escHtml(px.short)}</span>` : ""}
              ${em.modId || em.modText ? `<button type="button" class="btn btn-sm btn-ghost craft-preview-btn" data-mod-id="${ctx.escHtml(em.modId || "")}" data-mod-text="${ctx.escHtml(em.modText || em.text || "")}">Preview Slam</button>` : ""}
            </div>
          </div>`;
        }).join("") : `<div class="dim" style="font-size:11.5px;padding:8px;">No Jewel Liquid Emotions available for this item state.</div>`;
      } else if (poolFilter === "bloodvials") {
        explorerBodyHtml = bloodvials.length ? bloodvials.map(bv => {
          const px = ctx.formatExDivPrice(bv.costEx, bv.costDiv);
          const topH = Array.isArray(bv.topHits) && bv.topHits[0] ? bv.topHits[0] : null;
          return `<div class="subbox" style="padding:7px 9px;display:flex;justify-content:space-between;align-items:center;gap:8px;flex-wrap:wrap;font-size:11.5px;">
            <div style="min-width:0;flex:1 1 180px;">
              <div style="display:flex;align-items:center;gap:5px;flex-wrap:wrap;">
                <b style="color:var(--crimson-bright);">${ctx.escHtml(bv.name || "Bloodvial")}</b>
                ${bv.poolSize ? `<span class="dim num" style="font-size:10px;">${bv.poolSize} mods · ${Math.round(Number(bv.hitChancePct || 0))}% hit</span>` : ""}
              </div>
              ${topH ? `<div class="dim" style="font-size:10.5px;margin-top:2px;">Top Hit: ${ctx.escHtml(topH.text || "")} (${ctx.fmtPobPct(topH.deltaDpsPct)} DPS, ${Number(topH.oddsPct || 0).toFixed(1)}%)</div>` : ""}
            </div>
            <div style="display:flex;gap:5px;align-items:center;flex-wrap:wrap;flex-shrink:0;">
              ${bv.evDpsPct != null && Math.abs(bv.evDpsPct) >= 0.05 ? `<span class="pill ${bv.evDpsPct >= 0 ? "pill-green" : "pill-red"} pill-xs num">E[Δ] ${ctx.fmtPobPct(bv.evDpsPct)} DPS</span>` : ""}
              ${bv.evEhpPct != null && Math.abs(bv.evEhpPct) >= 0.05 ? `<span class="pill ${bv.evEhpPct >= 0 ? "pill-blue" : "pill-red"} pill-xs num">${ctx.fmtPobPct(bv.evEhpPct)} eHP</span>` : ""}
              ${px.short ? `<span class="pill pill-amber pill-xs num" title="${ctx.escHtml(px.full)}">${ctx.escHtml(px.short)}</span>` : ""}
              ${topH && (topH.modId || topH.text) ? `<button type="button" class="btn btn-sm btn-ghost craft-preview-btn" data-mod-id="${ctx.escHtml(topH.modId || "")}" data-mod-text="${ctx.escHtml(topH.text || "")}">Preview Top</button>` : ""}
            </div>
          </div>`;
        }).join("") : `<div class="dim" style="font-size:11.5px;padding:8px;">No eligible Bloodvials for this item state.</div>`;
      } else {
        let rows = poolFilter === "corrupted" ? [...corruptedGroups] : [...allGroups];
        if (poolFilter === "prefix") rows = rows.filter(g => g.kind === "Prefix" && g.pool === "normal");
        else if (poolFilter === "suffix") rows = rows.filter(g => g.kind === "Suffix" && g.pool === "normal");
        else if (poolFilter === "desecrated") rows = rows.filter(g => g.pool === "desecrated");
        else if (poolFilter === "bloodmarked") rows = rows.filter(g => g.pool === "bloodmarked");

        if (selTag) {
          rows = rows.filter(g => (g.modTags || []).some(t => String(t).toLowerCase() === selTag.toLowerCase()));
        }
        if (minIlvl > 0) {
          rows = rows.filter(g => (g.tiers || []).some(t => Number(t.level || 0) >= minIlvl) || Number(g.topLevel || 0) >= minIlvl);
        }

        if (sortBy === "odds") {
          rows.sort((a, b) => Number(b.oddsPct || 0) - Number(a.oddsPct || 0));
        } else if (sortBy === "tier") {
          rows.sort((a, b) => Number(b.topLevel || 0) - Number(a.topLevel || 0));
        } else {
          rows.sort((a, b) => Number(b.maxDeltaScore || 0) - Number(a.maxDeltaScore || 0) || Number(b.maxDeltaDpsPct || 0) - Number(a.maxDeltaDpsPct || 0));
        }

        explorerBodyHtml = rows.length ? rows.map(g => {
          const gKey = `${g.pool}:${g.kind}:${g.group}`;
          const isOpen = craftLabUi.expanded.has(gKey);
          const filteredTiers = (g.tiers || []).filter(t => minIlvl <= 0 || Number(t.level || 0) >= minIlvl);
          const kindBadge = g.kind === "Prefix" ? `<span class="pill pill-blue pill-xs">P</span>` : (g.kind === "Suffix" ? `<span class="pill pill-amber pill-xs">S</span>` : `<span class="pill pill-red pill-xs">V</span>`);
          return `<div class="craft-group-row ${g.homogenisingMatch ? "is-homog" : ""}">
            <div class="craft-group-head" data-gkey="${ctx.escHtml(gKey)}" style="flex-wrap:wrap;">
              <div style="display:flex;align-items:center;gap:6px;min-width:0;flex:1 1 180px;">
                ${kindBadge}
                <div style="min-width:0;flex:1;">
                  <div style="font-size:11.5px;font-weight:600;color:var(--text);white-space:nowrap;overflow:hidden;text-overflow:ellipsis;">
                    ${ctx.escHtml(g.topText || g.label || g.group)}
                  </div>
                  <div class="dim" style="font-size:10px;font-weight:400;">
                    T${g.topTierRank || 1}/${g.totalBaseTiers || 1} (ilvl ${g.topLevel}) · ${filteredTiers.length} tier${filteredTiers.length === 1 ? "" : "s"}${g.homogenisingMatch ? ` · <span style="color:var(--cyan);">Homog. Match</span>` : ""}${g.bloodvial ? ` · ${ctx.escHtml(g.bloodvial)}` : ""}${g.lordTag ? ` · ${ctx.escHtml(g.lordTag)}` : ""}
                  </div>
                </div>
              </div>
              <div style="display:flex;align-items:center;gap:5px;flex-wrap:wrap;flex-shrink:0;">
                <span class="num" style="font-size:10.5px;color:var(--muted);">${Number(g.oddsPct || 0).toFixed(1)}%</span>
                ${Math.abs(g.maxDeltaDpsPct || 0) >= 0.05 ? `<span class="pill ${g.maxDeltaDpsPct > 0 ? "pill-green" : "pill-red"} pill-xs num">${ctx.fmtPobPct(g.maxDeltaDpsPct)} DPS</span>` : ""}
                ${Math.abs(g.maxDeltaEhpPct || 0) >= 0.05 ? `<span class="pill ${g.maxDeltaEhpPct > 0 ? "pill-blue" : "pill-red"} pill-xs num">${ctx.fmtPobPct(g.maxDeltaEhpPct)} eHP</span>` : ""}
                <span class="dim" style="font-size:10px;">${isOpen ? "▴" : "▾"}</span>
              </div>
            </div>
            ${isOpen ? `<div class="craft-group-tiers">
              ${filteredTiers.map(t => {
                const isPrevLoad = craftLabUi.previewLoadingId && craftLabUi.previewLoadingId === (t.modId || t.text);
                return `<div style="display:flex;align-items:center;justify-content:space-between;gap:6px;flex-wrap:wrap;font-size:11px;padding:3px 4px;background:rgba(8,12,22,0.55);border-radius:3px;">
                  <div style="min-width:0;flex:1 1 160px;">
                    <span class="pill pill-xs num">T${t.tierRank || 1}</span>
                    <span class="dim num" style="font-size:10px;"> ilvl ${t.level} · </span>
                    <span>${ctx.escHtml(t.text || t.affix)}</span>
                  </div>
                  <div style="display:flex;align-items:center;gap:5px;flex-wrap:wrap;flex-shrink:0;">
                    <span class="dim num" style="font-size:10px;">${Number(t.oddsPct || 0).toFixed(2)}%</span>
                    ${Math.abs(t.deltaDpsPct || 0) >= 0.05 ? `<span class="num" style="color:${t.deltaDpsPct > 0 ? "var(--sage)" : "var(--crimson)"};">${ctx.fmtPobPct(t.deltaDpsPct)}</span>` : ""}
                    <button type="button" class="btn btn-sm btn-ghost craft-preview-btn" data-mod-id="${ctx.escHtml(t.modId || "")}" data-mod-text="${ctx.escHtml(t.text || "")}" style="padding:1px 6px;font-size:10px;" ${isPrevLoad ? "disabled" : ""}>${isPrevLoad ? "…" : "Preview Slam"}</button>
                  </div>
                </div>`;
              }).join("")}
            </div>` : ""}
          </div>`;
        }).join("") : `<div class="dim" style="font-size:11.5px;padding:10px;text-align:center;">No rollable mods match the selected filters.</div>`;
      }

      root.innerHTML = `
        ${headerHtml}
        ${bvcCardHtml}
        ${previewHtml}
        ${leaderboardHtml}
        <div class="mt-12">
          <div class="subbox-hdr" style="margin-bottom:6px;flex-wrap:wrap;gap:6px;">
            <b style="font-size:11.5px;color:var(--gold-bright);">What Can Still Roll? Pool Explorer</b>
            <div style="display:flex;gap:5px;align-items:center;flex-wrap:wrap;">
              <select id="craftMinIlvlSel" class="pob-cfg-select" aria-label="Minimum mod ilvl">
                <option value="0" ${minIlvl === 0 ? "selected" : ""}>Min ilvl: All</option>
                <option value="35" ${minIlvl === 35 ? "selected" : ""}>35+ (Greater)</option>
                <option value="50" ${minIlvl === 50 ? "selected" : ""}>50+ (Perfect)</option>
              </select>
              <select id="craftSortSel" class="pob-cfg-select" aria-label="Sort rollable mods">
                <option value="impact" ${sortBy === "impact" ? "selected" : ""}>Sort: PoB2 Impact</option>
                <option value="odds" ${sortBy === "odds" ? "selected" : ""}>Sort: Odds %</option>
                <option value="tier" ${sortBy === "tier" ? "selected" : ""}>Sort: Tier ilvl</option>
              </select>
            </div>
          </div>
          <div class="seg-group" id="craftPoolFilterBar" style="flex-wrap:wrap;margin-bottom:6px;">
            <button type="button" class="seg-btn ${poolFilter === "all" ? "active" : ""}" data-cpool="all">All (${allGroups.length})</button>
            <button type="button" class="seg-btn ${poolFilter === "prefix" ? "active" : ""}" data-cpool="prefix">Prefix (${pCnt})</button>
            <button type="button" class="seg-btn ${poolFilter === "suffix" ? "active" : ""}" data-cpool="suffix">Suffix (${sCnt})</button>
            ${desCnt ? `<button type="button" class="seg-btn ${poolFilter === "desecrated" ? "active" : ""}" data-cpool="desecrated">Desecrated (${desCnt})</button>` : ""}
            ${bmCnt ? `<button type="button" class="seg-btn ${poolFilter === "bloodmarked" ? "active" : ""}" data-cpool="bloodmarked">Bloodmarked (${bmCnt})</button>` : ""}
            ${bloodvials.length ? `<button type="button" class="seg-btn ${poolFilter === "bloodvials" ? "active" : ""}" data-cpool="bloodvials">Bloodvials (${bloodvials.length})</button>` : ""}
            ${emotions.length ? `<button type="button" class="seg-btn ${poolFilter === "emotions" ? "active" : ""}" data-cpool="emotions">Emotions (${emotions.length})</button>` : ""}
            ${essences.length ? `<button type="button" class="seg-btn ${poolFilter === "essence" ? "active" : ""}" data-cpool="essence">Essence (${essences.length})</button>` : ""}
            ${corruptedGroups.length ? `<button type="button" class="seg-btn ${poolFilter === "corrupted" ? "active" : ""}" data-cpool="corrupted">Corrupted (${corruptedGroups.length})</button>` : ""}
          </div>
          ${topTags.length ? `<div style="display:flex;gap:4px;flex-wrap:wrap;margin-bottom:7px;">
            ${selTag ? `<button type="button" class="btn btn-sm btn-ghost craft-tag-btn" data-ctag="" style="padding:1px 6px;font-size:10px;">× Clear Tag</button>` : ""}
            ${topTags.map(([tg, cnt]) => {
              const isHomog = existingTagSet.has(tg.toLowerCase());
              const isAct = selTag.toLowerCase() === tg.toLowerCase();
              return `<button type="button" class="btn btn-sm craft-tag-btn ${isAct ? "btn-brass" : (isHomog ? "btn-blue" : "btn-ghost")}" data-ctag="${ctx.escHtml(tg)}" style="padding:1px 6px;font-size:10px;" title="${isHomog ? "Homogenising Omen matching tag!" : "Filter pool by mod tag"}">${isHomog ? `${ctx.ico("star")} ` : ""}${ctx.escHtml(tg)} (${cnt})</button>`;
            }).join("")}
          </div>` : ""}
          <div style="display:flex;flex-direction:column;gap:5px;max-height:320px;overflow-y:auto;">${explorerBodyHtml}</div>
        </div>
      `;

      const refBtn = document.getElementById("craftLabRefreshBtn");
      if (refBtn) refBtn.onclick = () => ensureCraftAnalysis(true);
      const studioBtn = document.getElementById("craftLabOpenStudioBtn");
      if (studioBtn) {
        studioBtn.onclick = () => {
          const rawItem = (target && target.item && target.item.raw) || "";
          if (typeof ctx.openCraftStudioWithItem === "function") {
            ctx.openCraftStudioWithItem(rawItem);
          }
        };
      }
      const coeBtn = document.getElementById("craftLabOpenCoeBtn");
      if (coeBtn) {
        coeBtn.onclick = () => {
          const rawItem = (target && target.item && target.item.raw) || "";
          if (!rawItem) return;
          const coeUrl = `https://beta.craftofexile.com/?game=poe2&eimport=${encodeURIComponent(rawItem)}`;
          if (typeof ctx.openExternalUrl === "function") {
            ctx.openExternalUrl(coeUrl);
          } else if (ctx.isLocalBridge && typeof ctx.apiFetch === "function") {
            ctx.apiFetch("/api/open-url", {
              method: "POST",
              headers: { "Content-Type": "application/json" },
              body: JSON.stringify({ url: coeUrl })
            }).catch(() => window.open(coeUrl, "_blank", "noopener"));
          } else {
            window.open(coeUrl, "_blank", "noopener");
          }
        };
      }
      const bvcCardEl = document.getElementById("craftLabBuyVsCraftCard");
      if (bvcCardEl) {
        const fetchCompBtn = bvcCardEl.querySelector('[data-action="fetch-comp"]');
        if (fetchCompBtn) fetchCompBtn.onclick = () => triggerBuyVsCraftMarketCheck(target, expectedKey);
        const shopBtn = bvcCardEl.querySelector('[data-action="shop-upgrade"]');
        if (shopBtn) shopBtn.onclick = () => openMarketUpgradeShopper(d.slotName || target.slotName);
      }
      const prevCls = document.getElementById("craftPreviewCloseBtn");
      if (prevCls) prevCls.onclick = () => { craftLabUi.preview = null; renderCraftLabPane(); };
      const ilvlSel = document.getElementById("craftMinIlvlSel");
      if (ilvlSel) ilvlSel.onchange = () => { craftLabUi.minIlvl = Number(ilvlSel.value) || 0; renderCraftLabPane(); };
      const sortSel = document.getElementById("craftSortSel");
      if (sortSel) sortSel.onchange = () => { craftLabUi.sort = sortSel.value || "impact"; renderCraftLabPane(); };
      root.querySelectorAll("[data-cact-sort]").forEach(b => {
        b.onclick = () => { craftLabUi.actionSort = b.dataset.cactSort || "ev"; renderCraftLabPane(); };
      });
      root.querySelectorAll("[data-cact-id]").forEach(row => {
        row.onclick = () => {
          const k = row.dataset.cactId || "";
          craftLabUi.expandedActionId = craftLabUi.expandedActionId === k ? "" : k;
          renderCraftLabPane();
        };
      });
      root.querySelectorAll("[data-cpool]").forEach(b => {
        b.onclick = () => { craftLabUi.pool = b.dataset.cpool; renderCraftLabPane(); };
      });
      root.querySelectorAll(".craft-tag-btn").forEach(b => {
        b.onclick = () => {
          const tg = b.dataset.ctag || "";
          craftLabUi.tag = (craftLabUi.tag.toLowerCase() === tg.toLowerCase()) ? "" : tg;
          renderCraftLabPane();
        };
      });
      root.querySelectorAll(".craft-group-head").forEach(r => {
        r.onclick = () => {
          const k = r.dataset.gkey;
          if (craftLabUi.expanded.has(k)) craftLabUi.expanded.delete(k);
          else craftLabUi.expanded.add(k);
          renderCraftLabPane();
        };
      });
      root.querySelectorAll(".craft-preview-btn").forEach(b => {
        b.onclick = (ev) => {
          ev.stopPropagation();
          triggerCraftPreviewSlam(b.dataset.modId || "", b.dataset.modText || "");
        };
      });
    }

    function renderCraftingNotesPane() {
      const slotSel = document.getElementById("buildSlotSelect");
      const bsn = document.getElementById("buildSlotNote");
      if (!slotSel || !bsn) return;
      const guidePack = ctx.activeGuidePack;
      const packSlots = guidePack && guidePack.gearAndCrafting && guidePack.gearAndCrafting.slots
        ? guidePack.gearAndCrafting.slots : null;
      if (packSlots && Object.keys(packSlots).length > 0) {
        const lvl = Number((ctx.pobSheet && ctx.pobSheet.level) || ctx.state.level || 1);
        const slotNames = Object.keys(packSlots);
        const curOpts = Array.from(slotSel.options).map(o => o.value).join("|");
        if (curOpts !== slotNames.join("|")) {
          slotSel.innerHTML = slotNames.map(sn => `<option value="${ctx.escHtml(sn)}">${ctx.escHtml(sn)}</option>`).join("");
          slotSel.onchange = () => { ctx.selectedBuildSlot = slotSel.value; renderCraftingNotesPane(); };
        }
        if (!slotNames.includes(ctx.selectedBuildSlot)) ctx.selectedBuildSlot = slotNames[0];
        slotSel.value = ctx.selectedBuildSlot;
        const entries = Array.isArray(packSlots[ctx.selectedBuildSlot]) ? packSlots[ctx.selectedBuildSlot] : [];
        const mSlot = entries.find(s => lvl >= (s.minLevel || 1) && lvl <= (s.maxLevel || 100)) || entries[0];
        bsn.innerHTML = mSlot ? ctx.formatSafeGuideText(mSlot.note || "") : `<span class="dim">No slot crafting note available for this level bracket.</span>`;
        return;
      }
      if (!ctx.isArcMercBuild()) {
        slotSel.innerHTML = `<option value="General">General PoE 2 Crafting</option>`;
        bsn.innerHTML = `<b>${ctx.escHtml(ctx.getActiveClassLabel())}</b> — Use the <b>PoB2 Craft Lab</b> above to inspect exact rollable affix odds, Omen EVs, and Slam Previews for any hovered or equipped item.`;
        return;
      }
      const bData = ctx.liveBuildData;
      if (bData && bData.ok) {
        const lvl = Number((ctx.pobSheet && ctx.pobSheet.level) || ctx.state.level || 1);
        const slotNames = [...new Set((bData.slots || []).map(s => s.slot))];
        if (slotNames.length && slotSel.options.length !== slotNames.length) {
          slotSel.innerHTML = slotNames.map(sn => `<option value="${ctx.escHtml(sn)}">${ctx.escHtml(sn)}</option>`).join("");
          slotSel.onchange = () => { ctx.selectedBuildSlot = slotSel.value; renderCraftingNotesPane(); };
        }
        if (slotNames.includes(ctx.selectedBuildSlot)) slotSel.value = ctx.selectedBuildSlot;
        const mSlot = (bData.slots || []).find(s => s.slot === ctx.selectedBuildSlot && lvl >= s.minLevel && lvl <= s.maxLevel)
          || (bData.slots || []).find(s => s.slot === ctx.selectedBuildSlot);
        bsn.innerHTML = mSlot ? ctx.formatPoE2BuildText(mSlot.text) : `<span class="dim">No slot crafting note available for this level bracket.</span>`;
      } else {
        bsn.innerHTML = `<span class="dim">Loading build crafting notes…</span>`;
      }
    }

    return {
      getCraftLabTargetItem,
      ensureCraftAnalysis,
      triggerCraftPreviewSlam,
      renderCraftLabPane,
      renderCraftingNotesPane,
      resetCache: (clearPreview = true) => {
        craftLabCache.key = "";
        craftLabCache.pendingKey = "";
        craftLabCache.loading = false;
        craftLabCache.error = "";
        craftLabCache.errorKey = "";
        craftBvcCache.key = "";
        craftBvcCache.pendingKey = "";
        craftBvcCache.buyVsCraft = null;
        craftBvcCache.currentMarket = null;
        craftBvcCache.loading = false;
        craftBvcCache.error = "";
        craftBvcCache.localSyncSig = "";
        craftBvcCache.localSyncSeq++;
        if (clearPreview) craftLabUi.preview = null;
      },
      getUi: () => craftLabUi,
      getCache: () => craftLabCache
    };
  };
})();
