/* ==========================================================================
   Omen — Gear & Trade Tab (Paperdoll, Item Inspector, PoB2 Upgrade Advisor,
   Smart Item Shopper, Combat Config Bar, Price History & Popup Craft Handoff)
   ========================================================================== */
(() => {
  "use strict";
  window.OmenModules = window.OmenModules || {};

  window.OmenModules.createGearTab = function createGearTab(ctx) {
    const CS = (window.OmenModules && window.OmenModules.compareShared) || {};
    // -------------------------------------------------------------------------
    // PRIVATE MODULE STATE
    // -------------------------------------------------------------------------
    let recentPriceHistory = [];
    let recentPriceHistoryLoading = false;
    let recentPriceHistoryLastFetchMs = 0;

    let scanMode = false;
    let scanSessionSeq = new Map();
    let scanSessionCounter = 0;

    let pobCfgReqSeq = 0;
    let advisorMaxBudgetKey = "all";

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
    let pobBuildDiagnosis = null;
    let pobBuildDiagnosisKey = "";
    let pobBuildDiagnosisLoadingKey = "";
    let pobBuildDiagnosisError = "";

    // Conversational Smart Item Shopper state (strictly user-triggered)
    let marketScanSlot = "";
    let marketScanPrompt = "";
    let marketScanGoal = "auto_fix";     // "auto_fix" | "max_dps" | "cap_resists" | "fix_spirit" | "max_ehp" | "fix_sustain" | "balanced"
    let marketScanGoalUserSet = false;
    let marketScanTargetIssueId = "";
    let marketScanJewelBase = "auto";    // "auto" | "ruby" | "emerald" | "sapphire"
    let marketScanLevelMode = "now";     // "now" | "plus3" | "plus5" | "any" (Equip Now default)
    let marketScanBudget = "15ex";       // "5ex" | "15ex" | "50ex" | "1div" | "5div" | "any"
    let marketScanMinGain = 1;           // 0 | 1 | 3 | 5 | 10 | 20
    let marketScanSort = "gain";         // "gain" | "value"
    let marketScanRequireFit = true;
    let marketScanApplyAttrCeilings = true; // Safe Attrs default ON
    let marketScanFairSockets = true;       // Fair Compare (runes/anoints + 20% qual) default ON
    let marketScanAutoMaxQuality = true;
    let marketScanNonUnique = true;
    let marketScanInstantOnly = true;    // Instant Buyout Only ("securable") default ON
    let marketScanExcludeCorrupted = false;
    let marketScanLoading = false;
    let marketScanResult = null;
    let marketScanError = "";
    let marketScanLastSig = "";
    let marketScanSeq = 0;
    let marketScanUnlockMods = [];
    let marketScanUnlockNote = "";

    // v8.8.0: Offline Virtual Multi-Slot Swap Cart state (persisted locally, max 12 slots)
    const VIRTUAL_CART_LS_KEY = "omen_virtual_swap_cart_v1";
    function loadVirtualCartFromStorage() {
      try {
        const raw = localStorage.getItem(VIRTUAL_CART_LS_KEY);
        if (!raw) return [];
        const parsed = JSON.parse(raw);
        if (!Array.isArray(parsed)) return [];
        let out = [];
        for (const entry of parsed) {
          out = CS.upsertVirtualCartItem(out, entry, 12);
        }
        return out;
      } catch (_) {
        return [];
      }
    }
    let virtualCartItems = loadVirtualCartFromStorage();
    let virtualCartFairCompare = true;
    let virtualCartLoading = false;
    let virtualCartResult = null;
    let virtualCartError = "";
    let virtualCartSeq = 0;
    let virtualCartLastStateHash = "";

    function saveVirtualCartToStorage() {
      try {
        if (!virtualCartItems.length) localStorage.removeItem(VIRTUAL_CART_LS_KEY);
        else localStorage.setItem(VIRTUAL_CART_LS_KEY, JSON.stringify(virtualCartItems));
      } catch (_) {}
    }

    function isItemInVirtualCart(slotName, rawText) {
      const normSlot = CS.normalizeCartSlotKey(slotName).toLowerCase();
      const rawTrim = String(rawText || "").trim();
      if (!normSlot || !rawTrim) return false;
      return virtualCartItems.some(
        it => CS.normalizeCartSlotKey(it.slotName).toLowerCase() === normSlot && String(it.rawText || "").trim() === rawTrim
      );
    }

    function pinItemToVirtualCart(entry, opts = {}) {
      if (!entry) return false;
      const slotName = CS.normalizeCartSlotKey(entry.slotName || entry.slot || "");
      const rawText = String(entry.rawText || entry.itemRaw || entry.raw || "").trim();
      if (!slotName || !rawText) {
        ctx.showToast("Item needs valid slot & clipboard text to pin to Virtual Cart");
        return false;
      }
      if (opts.toggle && isItemInVirtualCart(slotName, rawText)) {
        removeVirtualCartSlot(slotName, opts.silentToast);
        return false;
      }
      const prevLen = virtualCartItems.length;
      const hadSlot = virtualCartItems.some(it => CS.normalizeCartSlotKey(it.slotName).toLowerCase() === slotName.toLowerCase());
      const next = CS.upsertVirtualCartItem(virtualCartItems, { ...entry, slotName, rawText }, 12);
      if (!hadSlot && next.length === prevLen && prevLen >= 12) {
        ctx.showToast("Virtual Swap Cart is full (max 12 slots) — remove a slot first");
        return false;
      }
      virtualCartItems = next;
      virtualCartLastStateHash = "";
      saveVirtualCartToStorage();
      renderVirtualCartDock();
      renderUpgradeAdvisor(computeGearSummary());
      if (ctx.pobEngineStatus && ctx.pobEngineStatus.ready) {
        runVirtualCartSimulation();
      }
      if (!opts.silentToast) {
        ctx.showToast(`Pinned ${entry.itemName || slotName} to Virtual Cart (${slotName})`);
      }
      return true;
    }

    function removeVirtualCartSlot(slotName, silentToast = false) {
      const norm = CS.normalizeCartSlotKey(slotName);
      virtualCartItems = CS.removeVirtualCartItem(virtualCartItems, norm);
      virtualCartLastStateHash = "";
      saveVirtualCartToStorage();
      if (!virtualCartItems.length) {
        virtualCartResult = null;
        virtualCartError = "";
        virtualCartLoading = false;
      }
      renderVirtualCartDock();
      renderUpgradeAdvisor(computeGearSummary());
      if (virtualCartItems.length > 0 && ctx.pobEngineStatus && ctx.pobEngineStatus.ready) {
        runVirtualCartSimulation();
      }
      if (!silentToast) ctx.showToast(`Removed ${norm} from Virtual Cart`);
    }

    function clearVirtualCart() {
      virtualCartItems = [];
      virtualCartResult = null;
      virtualCartError = "";
      virtualCartLoading = false;
      virtualCartLastStateHash = "";
      saveVirtualCartToStorage();
      renderVirtualCartDock();
      renderUpgradeAdvisor(computeGearSummary());
      ctx.showToast("Cleared Virtual Swap Cart");
    }

    async function runVirtualCartSimulation() {
      if (!virtualCartItems.length || !ctx.isLocalBridge || !(ctx.pobEngineStatus && ctx.pobEngineStatus.ready)) {
        return;
      }
      const seq = ++virtualCartSeq;
      virtualCartLoading = true;
      virtualCartError = "";
      renderVirtualCartDock();
      try {
        const res = await (await ctx.apiFetch("/api/calc/compare-cart", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({
            items: virtualCartItems.map(it => ({
              id: it.id,
              slotName: it.slotName,
              rawText: it.rawText,
              priceEx: it.priceEx,
              priceDiv: it.priceDiv
            })),
            fairSockets: !!virtualCartFairCompare,
            autoMaxQuality: !!virtualCartFairCompare
          })
        })).json();
        if (seq !== virtualCartSeq) return;
        virtualCartResult = res;
        virtualCartLastStateHash = (ctx.pobEngineStatus && ctx.pobEngineStatus.stateHash) || "init";
        virtualCartError = (res && !res.ok && res.error) ? String(res.error) : "";
      } catch (e) {
        if (seq !== virtualCartSeq) return;
        virtualCartError = String(e || "Virtual Cart simulation failed");
      } finally {
        if (seq === virtualCartSeq) {
          virtualCartLoading = false;
          renderVirtualCartDock();
        }
      }
    }

    function splitUnlockFiltersForPayload(unlockMods) {
      const statMods = [];
      let minSpirit = null;
      if (Array.isArray(unlockMods)) {
        for (const wm of unlockMods) {
          if (!wm || typeof wm !== "object") continue;
          const sid = String(wm.statId || "").trim().toLowerCase();
          if (sid === "equipment.spirit") {
            const spVal = Number(wm.minSpirit != null ? wm.minSpirit : wm.min);
            if (Number.isFinite(spVal) && spVal > 0) {
              minSpirit = minSpirit != null ? Math.max(minSpirit, Math.ceil(spVal)) : Math.ceil(spVal);
            }
          } else if (sid) {
            statMods.push(wm);
          }
        }
      }
      return { wantedMods: statMods, minSpirit };
    }

    function triggerTwoStepUnlock(sourceEntry, step) {
      if (!step || !step.enablerSlot) return;
      if (sourceEntry && (sourceEntry.rawText || sourceEntry.itemRaw || sourceEntry.raw)) {
        const srcSlot = CS.normalizeCartSlotKey(sourceEntry.slotName || sourceEntry.slot || "");
        const srcRaw = String(sourceEntry.rawText || sourceEntry.itemRaw || sourceEntry.raw || "").trim();
        if (srcSlot && srcRaw && !isItemInVirtualCart(srcSlot, srcRaw)) {
          pinItemToVirtualCart({ ...sourceEntry, slotName: srcSlot, rawText: srcRaw }, { silentToast: true });
        }
      }
      const wm = CS.buildUnlockWantedMod(step);
      marketScanUnlockMods = wm ? [wm] : [];
      const srcLabel = sourceEntry ? (sourceEntry.itemName || sourceEntry.slotName || "item") : "Cart";
      marketScanUnlockNote = `${srcLabel}: ${step.summary || `${step.enablerSlot} (${step.label})`}`;
      ctx.state.advisorView = "market";
      const normEnabler = normalizeMarketSlotForUi(step.enablerSlot);
      if (normEnabler) marketScanSlot = normEnabler;
      marketScanGoal = normalizeUiShopperGoal(step.goalMode) || "auto_fix";
      marketScanGoalUserSet = true;
      marketScanTargetIssueId = "";
      marketScanPrompt = "";
      marketScanApplyAttrCeilings = true;
      marketScanFairSockets = true;
      marketScanAutoMaxQuality = true;
      ctx.saveState();
      ctx.setTab("gear");
      renderVirtualCartDock();
      renderUpgradeAdvisor(computeGearSummary());
      const advCard = document.getElementById("upgradeAdvisorCard");
      if (advCard && typeof advCard.scrollIntoView === "function") {
        advCard.scrollIntoView({ behavior: "smooth", block: "start" });
      }
      if (ctx.pobEngineStatus && ctx.pobEngineStatus.ready) {
        runMarketUpgradeScan("");
      } else {
        ctx.showToast(`Prepared 2-Step Unlock shop for ${step.enablerSlot} (${step.label})`);
      }
    }

    function renderVirtualCartDock() {
      const dock = document.getElementById("virtualCartDock");
      if (!dock) return;
      if (!virtualCartItems.length) {
        dock.style.display = "none";
        dock.innerHTML = "";
        return;
      }
      dock.style.display = "flex";

      const curHash = (ctx.pobEngineStatus && ctx.pobEngineStatus.stateHash) || "init";
      if (ctx.isLocalBridge && ctx.pobEngineStatus && ctx.pobEngineStatus.ready && !virtualCartLoading && virtualCartLastStateHash !== curHash) {
        runVirtualCartSimulation();
      }

      const divRate = (virtualCartResult && Number(virtualCartResult.divRate) > 1)
        ? Number(virtualCartResult.divRate)
        : ((Number.isFinite(ctx.liveDivinePrice) && ctx.liveDivinePrice > 1) ? ctx.liveDivinePrice : 300);
      const costSum = CS.summarizeVirtualCartCost(virtualCartItems, divRate);
      const simBySlot = new Map();
      if (virtualCartResult && Array.isArray(virtualCartResult.items)) {
        for (const si of virtualCartResult.items) {
          if (si && si.slotName) {
            simBySlot.set(CS.normalizeCartSlotKey(si.slotName).toLowerCase(), si);
          }
        }
      }

      const cardsHtml = virtualCartItems.map((it) => {
        const simInfo = simBySlot.get(CS.normalizeCartSlotKey(it.slotName).toLowerCase()) || null;
        const hasErr = Boolean(simInfo && simInfo.ok === false);
        const rarLo = String(it.rarity || "").toLowerCase();
        const rarCls = (rarLo === "unique" || rarLo === "relic") ? "rar-unique" : (rarLo === "magic" ? "rar-magic" : "");
        const artUrl = ctx.resolveRealItemArtUrl(it.itemName, it.baseName || "", it.iconUrl || "");
        const href = it.directTradeUrl || it.tradeUrl || "";
        const fairNotesTxt = (simInfo && Array.isArray(simInfo.fairNotes) && simInfo.fairNotes.length)
          ? simInfo.fairNotes.join(", ")
          : "";
        const subTxt = hasErr
          ? (simInfo.error || "Could not simulate")
          : (fairNotesTxt ? `Fair: ${fairNotesTxt}` : (it.baseName || (it.source === "inspector" ? "From Inspector" : "Pinned Listing")));
        return `<div class="vcart-slot-card ${hasErr ? "is-err" : ""}">
          ${ctx.renderArtThumbFrame(artUrl, "is-sm")}
          <div class="vcart-slot-info">
            <div class="vcart-slot-kicker">
              <span>${ctx.escHtml(it.slotName)}</span>
              ${it.priceDisplay ? `<span class="pill pill-brass pill-xs num">${ctx.escHtml(it.priceDisplay)}</span>` : ""}
            </div>
            <div class="vcart-slot-name ${rarCls}" title="${ctx.escHtml(it.itemName)}">${ctx.escHtml(it.itemName)}</div>
            <div class="vcart-slot-sub" title="${ctx.escHtml(subTxt)}">${ctx.escHtml(subTxt)}</div>
          </div>
          <div class="vcart-slot-btns">
            ${href ? `<a href="${ctx.escHtml(href)}" target="_blank" rel="noopener" class="btn btn-sm btn-ghost" style="padding:2px 6px;" title="Open Trade 2 listing">↗</a>` : ""}
            <button type="button" class="btn btn-sm btn-ghost vcart-rm-btn" data-vcart-rm="${ctx.escHtml(it.slotName)}" style="padding:2px 6px;" title="Remove ${ctx.escHtml(it.slotName)} from Virtual Cart" aria-label="Remove ${ctx.escHtml(it.slotName)}">×</button>
          </div>
        </div>`;
      }).join("");

      let simHtml = "";
      if (!ctx.pobEngineStatus || !ctx.pobEngineStatus.ready) {
        simHtml = `<div class="vcart-sim-panel"><span class="dim" style="font-size:11px;">Waiting for embedded PoB2 engine to simulate combined cart…</span></div>`;
      } else if (virtualCartLoading) {
        simHtml = `<div class="vcart-sim-panel"><span class="dim" style="font-size:11px;">Simulating ${virtualCartItems.length} pinned slot${virtualCartItems.length === 1 ? "" : "s"} simultaneously in Path of Building 2…</span></div>`;
      } else if (virtualCartError) {
        simHtml = `<div class="pob-warn-box">${ctx.ico("warn")} ${ctx.escHtml(virtualCartError)}</div>`;
      } else if (virtualCartResult && virtualCartResult.delta) {
        const d = virtualCartResult.delta;
        const ev = virtualCartResult.evaluation || null;
        const statusUp = String((ev && ev.status) || (virtualCartResult.fitOk ? "PASS" : "BREAKS")).toUpperCase();
        const panelTone = statusUp === "FIXES" ? "is-fixes" : (statusUp === "BREAKS" ? "is-breaks" : "is-pass");
        const statusPill = statusUp === "FIXES"
          ? `<span class="shopper-status-pill is-fixes">${ctx.ico("shieldCheck")} FIXES</span>`
          : (statusUp === "BREAKS"
            ? `<span class="shopper-status-pill is-breaks">${ctx.ico("warn")} BREAKS</span>`
            : `<span class="shopper-status-pill is-pass">${ctx.ico("check")} PASS</span>`);
        const headlineBits = formatDeltaHeadlineBits(d);
        const headlineStr = headlineBits.length ? headlineBits.join(" · ") : "0.0% Net Change";
        const issuesFixed = (ev && Array.isArray(ev.issuesFixed)) ? ev.issuesFixed.filter(Boolean) : [];
        const issuesBroken = (ev && Array.isArray(ev.issuesBroken)) ? ev.issuesBroken.filter(Boolean) : [];
        const issuesDiffHtml = (issuesFixed.length || issuesBroken.length)
          ? `<div class="shopper-issues-diff">
              ${issuesFixed.map(f => `<span class="shopper-issue-chip is-fixed">${ctx.ico("check")} ${ctx.escHtml(f)}</span>`).join("")}
              ${issuesBroken.map(b => `<span class="shopper-issue-chip is-broken">${ctx.ico("warn")} ${ctx.escHtml(b)}</span>`).join("")}
            </div>`
          : "";
        const chips = [];
        if (Math.abs(d.clearDpsPct || 0) >= 0.05) chips.push({ txt: `${ctx.fmtPobPct(d.clearDpsPct)} DPS`, good: d.clearDpsPct > 0 });
        if (d.bossDpsPct != null && Math.abs(d.bossDpsPct) >= 0.05 && Math.abs(d.bossDpsPct - (d.clearDpsPct || 0)) >= 0.25) {
          chips.push({ txt: `${ctx.fmtPobPct(d.bossDpsPct)} Boss`, good: d.bossDpsPct > 0 });
        }
        if (Math.abs(d.ehpPct || 0) >= 0.05) chips.push({ txt: `${ctx.fmtPobPct(d.ehpPct)} eHP`, good: d.ehpPct > 0 });
        if (Math.abs(d.worstMaxHitDelta || 0) >= 1) chips.push({ txt: `${ctx.fmtPobInt(d.worstMaxHitDelta)} Max Hit`, good: d.worstMaxHitDelta > 0 });
        if (d.lifeDelta) chips.push({ txt: `${ctx.fmtPobInt(d.lifeDelta)} Life`, good: d.lifeDelta > 0 });
        if (d.esDelta) chips.push({ txt: `${ctx.fmtPobInt(d.esDelta)} ES`, good: d.esDelta > 0 });
        if (d.spiritDelta) chips.push({ txt: `${ctx.fmtPobInt(d.spiritDelta)} Spirit`, good: d.spiritDelta > 0 });
        if (d.fireResDelta) chips.push({ txt: `${ctx.fmtPobInt(d.fireResDelta)}% Fire`, good: d.fireResDelta > 0 });
        if (d.coldResDelta) chips.push({ txt: `${ctx.fmtPobInt(d.coldResDelta)}% Cold`, good: d.coldResDelta > 0 });
        if (d.lightResDelta) chips.push({ txt: `${ctx.fmtPobInt(d.lightResDelta)}% Light`, good: d.lightResDelta > 0 });
        if (d.chaosResDelta) chips.push({ txt: `${ctx.fmtPobInt(d.chaosResDelta)}% Chaos`, good: d.chaosResDelta > 0 });
        const attrBits = [];
        if (d.strDelta) attrBits.push(`${d.strDelta > 0 ? "+" : ""}${d.strDelta} Str`);
        if (d.dexDelta) attrBits.push(`${d.dexDelta > 0 ? "+" : ""}${d.dexDelta} Dex`);
        if (d.intDelta) attrBits.push(`${d.intDelta > 0 ? "+" : ""}${d.intDelta} Int`);
        if (attrBits.length) chips.push({ txt: attrBits.join(" "), good: (d.strDelta || 0) + (d.dexDelta || 0) + (d.intDelta || 0) >= 0 });
        if (Math.abs(d.moveSpeedDeltaPct || 0) >= 0.5) chips.push({ txt: `${ctx.fmtPobInt(Math.round(d.moveSpeedDeltaPct))}% MS`, good: d.moveSpeedDeltaPct > 0 });
        if (Math.abs(d.manaSustainNetDelta || 0) >= 1) chips.push({ txt: `${d.manaSustainNetDelta > 0 ? "+" : ""}${Math.round(d.manaSustainNetDelta)}/s Mana`, good: d.manaSustainNetDelta > 0 });
        if (Math.abs(d.lifeRegenNetDelta || 0) >= 1) chips.push({ txt: `${d.lifeRegenNetDelta > 0 ? "+" : ""}${Math.round(d.lifeRegenNetDelta)}/s Regen`, good: d.lifeRegenNetDelta > 0 });

        const cartWarns = CS.buildDeltaWarnings(d);
        const cartUnlockSteps = Array.isArray(virtualCartResult.unlockSteps) ? virtualCartResult.unlockSteps : [];
        const cartUnlockHtml = cartUnlockSteps.length
          ? `<div class="shopper-unlock-bar">
              <div class="shopper-unlock-txt">
                <span>${ctx.ico("unlock")}</span>
                <span><b>Next Unlock Step:</b> ${ctx.escHtml(cartUnlockSteps[0].summary || `Shop ${cartUnlockSteps[0].enablerSlot} (${cartUnlockSteps[0].label})`)}</span>
              </div>
              <div class="shopper-unlock-btns">
                ${cartUnlockSteps.slice(0, 2).map((st, si) => `<button type="button" class="btn btn-sm btn-brass vcart-unlock-btn" data-vcart-unlock-idx="${si}">Shop ${ctx.escHtml(st.enablerSlot)} (${ctx.escHtml(st.label)}) →</button>`).join("")}
              </div>
            </div>`
          : "";

        simHtml = `<div class="vcart-sim-panel ${panelTone}">
          <div class="vcart-sim-top">
            <div class="vcart-sim-verdict">
              ${statusPill}
              <span>Combined Swap (${virtualCartResult.appliedCount || virtualCartItems.length} slot${(virtualCartResult.appliedCount || virtualCartItems.length) === 1 ? "" : "s"}):</span>
              <span style="color:var(--gold-bright);" class="num">${ctx.escHtml(headlineStr)}</span>
            </div>
            <span class="dim num" style="font-size:10px;">PoB2 simulated in ${virtualCartResult.calcMs || 0}ms · Non-destructive</span>
          </div>
          ${issuesDiffHtml}
          ${chips.length ? `<div class="advisor-weights">${chips.slice(0, 14).map(c => `<span class="adv-chip ${c.good ? "chip-good" : "chip-bad"}">${ctx.escHtml(c.txt)}</span>`).join("")}</div>` : ""}
          ${cartWarns.length ? `<div class="pob-warn-box" style="padding:4px 7px;font-size:10.5px;">${ctx.ico("warn")} ${cartWarns.map(w => ctx.escHtml(w)).join(" · ")}</div>` : ""}
          ${cartUnlockHtml}
        </div>`;
      }

      dock.innerHTML = `
        <div class="vcart-hdr">
          <div class="vcart-title-wrap">
            <span class="vcart-title-ico">${ctx.ico("cart")}</span>
            <span class="card-title" style="font-size:12.5px;">Virtual Swap Cart</span>
            <span class="pill pill-brass pill-xs num">${virtualCartItems.length} / 12 Slot${virtualCartItems.length === 1 ? "" : "s"}</span>
            ${costSum.display ? `<span class="pill pill-green pill-xs num" title="Total pinned listing cost">${ctx.escHtml(costSum.display)}</span>` : ""}
          </div>
          <div class="vcart-actions">
            <label class="market-scope-check ${virtualCartFairCompare ? "on" : ""}" style="margin:0;" title="Simulate pinned items with 20% Quality, copied Anoints/Catalysts & legal equipped Runes">
              <input id="vcartFairCb" type="checkbox" ${virtualCartFairCompare ? "checked" : ""} />Fair Compare
            </label>
            <button id="vcartSimBtn" type="button" class="btn btn-sm btn-ghost" ${virtualCartLoading ? "disabled" : ""} title="Re-run simultaneous PoB2 simulation">${ctx.ico("refresh")} Simulate</button>
            <button id="vcartClearBtn" type="button" class="btn btn-sm btn-ghost" style="color:var(--crimson-bright);">Clear</button>
          </div>
        </div>
        <div class="vcart-items-grid">${cardsHtml}</div>
        ${simHtml}
      `;

      dock.querySelectorAll(".vcart-rm-btn").forEach(btn => {
        btn.onclick = () => removeVirtualCartSlot(btn.dataset.vcartRm);
      });
      const fairCb = document.getElementById("vcartFairCb");
      if (fairCb) {
        fairCb.onchange = () => {
          virtualCartFairCompare = fairCb.checked;
          runVirtualCartSimulation();
        };
      }
      const simBtn = document.getElementById("vcartSimBtn");
      if (simBtn) simBtn.onclick = () => runVirtualCartSimulation();
      const clrBtn = document.getElementById("vcartClearBtn");
      if (clrBtn) clrBtn.onclick = () => clearVirtualCart();
      dock.querySelectorAll(".vcart-unlock-btn").forEach(btn => {
        btn.onclick = () => {
          const steps = (virtualCartResult && Array.isArray(virtualCartResult.unlockSteps)) ? virtualCartResult.unlockSteps : [];
          const st = steps[Number(btn.dataset.vcartUnlockIdx)];
          if (st) triggerTwoStepUnlock(null, st);
        };
      });
    }

    const pobSlotWeightsCache = new Map();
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
    let pobCompareSeq = 0;

    let selectedPaperdollSlot = null;
    let lastCraftHandoffTs = 0;
    let eventsBound = false;

    // -------------------------------------------------------------------------
    // RECENT PRICE HISTORY & F6 SCAN MODE
    // -------------------------------------------------------------------------
    const formatRelativeAgeMs = (tsRaw) => CS.formatRelativeAge(tsRaw);
    const buildPriceCheckBoNote = (entry) => CS.buildQuickListBoTag(entry);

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
        const artUrl = ctx.resolveRealItemArtUrl(nm, base, entry.iconUrl || entry.icon || "");
        const hasRaw = Boolean(entry.raw || entry.rawText);
        const slotTxt = String(entry.slotName || entry.slot || "");
        const dpsPctNum = Number(entry.clearDpsPct || 0);
        const dpsBit = Number.isFinite(dpsPctNum) && Math.abs(dpsPctNum) >= 0.1
          ? `${dpsPctNum > 0 ? "+" : ""}${dpsPctNum.toFixed(1)}% DPS`
          : "";
        const listBit = Number(entry.listingCount || 0) > 0 ? `${Number(entry.listingCount)} listings` : "";
        const subBits = [base && base.toLowerCase() !== nm.toLowerCase() ? base : "", slotTxt, dpsBit, listBit, ageTxt].filter(Boolean).join(" · ");
        return `<div class="recent-price-row ${hasRaw ? "clickable" : ""}" data-rp-idx="${idx}" title="${hasRaw ? "Click to open in Item Inspector" : ctx.escHtml(nm)}">
          ${ctx.renderArtThumbFrame(artUrl, "is-sm")}
          <div class="recent-price-info">
            <div class="recent-price-name ${rarCls}">${ctx.escHtml(nm)}</div>
            ${subBits ? `<div class="recent-price-sub">${ctx.escHtml(subBits)}</div>` : ""}
          </div>
          <div class="recent-price-actions">
            <span class="pill pill-brass pill-xs num">${ctx.escHtml(pxDisplay)}</span>
            ${boNote ? `<button type="button" class="btn btn-sm btn-ghost rp-copy-bo" data-bo="${ctx.escHtml(boNote)}" title="Copy ${ctx.escHtml(boNote)} for merchant / stash pricing">~b/o</button>` : ""}
            ${entry.tradeUrl && /^https:\/\//i.test(String(entry.tradeUrl).trim()) ? `<a href="${ctx.escHtml(String(entry.tradeUrl).trim())}" target="_blank" rel="noopener" class="btn btn-sm btn-ghost" title="Open Trade 2 search" onclick="event.stopPropagation()">↗</a>` : ""}
          </div>
        </div>`;
      }).join("");

      body.querySelectorAll(".rp-copy-bo").forEach(btn => {
        btn.onclick = (ev) => {
          ev.stopPropagation();
          const note = btn.dataset.bo || "";
          if (note) ctx.copyText(note, `Copied ${note}`);
        };
      });
      body.querySelectorAll(".recent-price-row.clickable").forEach(row => {
        row.onclick = () => {
          const entry = list[Number(row.dataset.rpIdx)];
          const rawTxt = entry && (entry.raw || entry.rawText);
          if (rawTxt && typeof evaluateItem === "function") {
            ctx.state.inspectorTab = "price";
            selectedPaperdollSlot = null;
            evaluateItem(rawTxt, true);
          }
        };
      });
    }

    async function fetchPriceHistory(force = false) {
      if (!ctx.isLocalBridge) {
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
        const res = await (await ctx.apiFetch("/api/price-history", { cache: "no-store" })).json();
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

    // -------------------------------------------------------------------------
    // TARGET SLOT MATCHING & SHOP QUERY HELPERS
    // -------------------------------------------------------------------------
    const normalizePobSlotKeyForMatch = (slotName) => CS.normalizePobSlotKeyForMatch(slotName);

    function findTargetItemForUiSlot(uiSlotKey) {
      if (!uiSlotKey) return null;
      const intel = ctx.getActiveTargetIntel();
      if (!Array.isArray(intel.targetItems) || !intel.targetItems.length) return null;
      const want = normalizePobSlotKeyForMatch(ctx.toPobSlotName(uiSlotKey));
      return intel.targetItems.find(it => it && normalizePobSlotKeyForMatch(it.slotName) === want) || null;
    }

    function buildShopQueryForTargetItem(targetItem, uiSlotKey) {
      if (!targetItem) return "";
      const rar = String(targetItem.rarity || "").toUpperCase();
      if (rar === "UNIQUE" || rar === "RELIC") {
        const uTitle = String(targetItem.title || targetItem.baseName || "").replace(/"/g, "").trim();
        return uTitle ? `unique:"${uTitle}"` : "";
      }
      const pobSlot = ctx.toPobSlotName(uiSlotKey || targetItem.slotName || "");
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
        if (/runic ward|maximum ward/i.test(m)) { pushKw("runic ward"); continue; }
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
      if (/^flask$/i.test(s)) return "Flask 1";
      if (/^charm\s*([1-3])$/i.test(s)) return `Charm ${s.match(/([1-3])/)[1]}`;
      if (/^charms?$/i.test(s)) return "Charm 1";
      if (/^weapon\s*1\s*swap$/i.test(s)) return "Weapon 1 Swap";
      if (/^weapon\s*2\s*swap$/i.test(s)) return "Weapon 2 Swap";
      if (/^ring$/i.test(s)) return "Ring 1";
      if (/^onehandweapon$/i.test(s)) return "Weapon 1";
      return ctx.toPobSlotName(s) || s;
    }

    function shopTargetItem(targetItem, uiSlotKey) {
      if (!targetItem) return;
      const query = buildShopQueryForTargetItem(targetItem, uiSlotKey);
      const rar = String(targetItem.rarity || "").toUpperCase();
      const isUniq = rar === "UNIQUE" || rar === "RELIC";
      const normSlot = normalizeMarketSlotForUi(uiSlotKey || targetItem.slotName || "");
      ctx.state.advisorView = "market";
      if (normSlot) marketScanSlot = normSlot;
      if (isUniq) marketScanNonUnique = false;
      marketScanPrompt = query;
      ctx.saveState();
      ctx.setTab("gear");
      renderUpgradeAdvisor(computeGearSummary());
      const advCard = document.getElementById("upgradeAdvisorCard");
      if (advCard) advCard.scrollIntoView({ behavior: "smooth", block: "start" });
      setTimeout(() => {
        const inp = document.getElementById("mktPromptInput");
        if (inp) { inp.value = query; inp.focus(); }
      }, 30);
      if (ctx.pobEngineStatus && ctx.pobEngineStatus.ready) {
        runMarketUpgradeScan(query);
      } else {
        ctx.showToast(`Prepared Target Shop query: "${query}" — click Shop Now once PoB2 is ready`);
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

    // -------------------------------------------------------------------------
    // POB2 ADVISOR FETCHERS (RUNES, ANOINTS, SLOTS, UNIQUES, SLOT WEIGHTS)
    // -------------------------------------------------------------------------
    async function ensurePobRuneAdvisor(force = false) {
      if (!ctx.isLocalBridge || !ctx.pobEngineStatus.ready) return;
      const mode = ctx.state.advisorMode || "balanced";
      const reqKey = `${ctx.pobEngineStatus.stateHash || "init"}|${mode}`;
      if (!force && (pobRuneAdvisorKey === reqKey || pobRuneAdvisorLoadingKey === reqKey)) return;
      pobRuneAdvisorLoadingKey = reqKey;
      pobRuneAdvisorError = "";
      renderUpgradeAdvisor(computeGearSummary());
      try {
        const res = await (await ctx.apiFetch(`/api/calc/advisor/runes?mode=${encodeURIComponent(mode)}&limit=18`, { cache: "no-store" })).json();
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
      if (!ctx.isLocalBridge || !ctx.pobEngineStatus.ready) return;
      const mode = ctx.state.advisorMode || "balanced";
      const reqKey = `${ctx.pobEngineStatus.stateHash || "init"}|${mode}`;
      if (!force && (pobAnointAdvisorKey === reqKey || pobAnointAdvisorLoadingKey === reqKey)) return;
      pobAnointAdvisorLoadingKey = reqKey;
      pobAnointAdvisorError = "";
      renderUpgradeAdvisor(computeGearSummary());
      try {
        const res = await (await ctx.apiFetch(`/api/calc/advisor/anoints?mode=${encodeURIComponent(mode)}&limit=18`, { cache: "no-store" })).json();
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
        ctx.renderTreeStats();
      }
    }

    function parseBudgetSpec(budgetKey) {
      const raw = String(budgetKey || "").trim().toLowerCase();
      if (!raw || raw === "any") return { any: true, key: "any", amount: 0, currency: "exalted", maxPriceEx: null, label: "Any" };
      const m = raw.match(/^(\d+(?:\.\d+)?)\s*(ex|exalt|exalted|div|divine)s?$/i);
      if (!m) return { any: true, key: "any", amount: 0, currency: "exalted", maxPriceEx: null, label: "Any" };
      const isDiv = m[2].startsWith("div");
      const rawNum = Number(m[1]);
      if (!Number.isFinite(rawNum) || rawNum <= 0) {
        return { any: true, key: "any", amount: 0, currency: "exalted", maxPriceEx: null, label: "Any" };
      }
      const amt = isDiv
        ? Math.max(0.05, Math.min(500, Math.round(rawNum * 100) / 100))
        : Math.max(1, Math.min(50000, Math.round(rawNum)));
      const divRate = (Number.isFinite(ctx.liveDivinePrice) && ctx.liveDivinePrice > 1) ? ctx.liveDivinePrice : 300;
      const maxPriceEx = isDiv ? Math.max(1, Math.round(amt * divRate)) : amt;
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

    function getAdvisorBudgetCapEx(key) {
      const divRate = (Number.isFinite(ctx.liveDivinePrice) && ctx.liveDivinePrice > 1) ? ctx.liveDivinePrice : 300;
      if (key === "10ex") return 10;
      if (key === "50ex") return 50;
      if (key === "1div") return divRate;
      if (key === "5div") return divRate * 5;
      return null;
    }

    function matchesAdvisorBudget(costEx) {
      const cap = getAdvisorBudgetCapEx(advisorMaxBudgetKey);
      if (cap == null) return true;
      // Bug 8: Exclude unpriced items when an explicit budget cap is selected!
      if (costEx == null || !Number.isFinite(Number(costEx)) || Number(costEx) <= 0) return false;
      return Number(costEx) <= cap;
    }

    function normalizeUiShopperGoal(rawGoal) {
      const g = String(rawGoal || "").trim().toLowerCase();
      if (g === "auto_fix" || g === "autofix" || g === "fix" || g === "fix_build") return "auto_fix";
      if (g === "dps" || g === "max_dps") return "max_dps";
      if (g === "cap_resists" || g === "resists" || g === "fix_resists") return "cap_resists";
      if (g === "fix_spirit" || g === "spirit") return "fix_spirit";
      if (g === "max_ehp" || g === "survival" || g === "ehp") return "max_ehp";
      if (g === "fix_sustain" || g === "sustain") return "fix_sustain";
      if (g === "balanced") return "balanced";
      return "";
    }

    function goalToLegacyMode(goal) {
      if (goal === "max_dps") return "dps";
      if (goal === "max_ehp" || goal === "cap_resists" || goal === "fix_spirit" || goal === "fix_sustain") return "survival";
      return "balanced";
    }

    async function ensurePobBuildDiagnosis(force = false) {
      if (!ctx.isLocalBridge || !ctx.pobEngineStatus.ready) return;
      const reqKey = ctx.pobEngineStatus.stateHash || "init";
      if (!force && (pobBuildDiagnosisKey === reqKey || pobBuildDiagnosisLoadingKey === reqKey)) return;
      pobBuildDiagnosisLoadingKey = reqKey;
      pobBuildDiagnosisError = "";
      if (ctx.state.activeTab === "gear" && ctx.state.advisorView === "market") {
        renderUpgradeAdvisor(computeGearSummary());
      }
      try {
        const res = await (await ctx.apiFetch("/api/calc/build-diagnosis", { cache: "no-store" })).json();
        if (pobBuildDiagnosisLoadingKey !== reqKey) return;
        if (res && res.ok) {
          pobBuildDiagnosis = res;
          pobBuildDiagnosisKey = reqKey;
          pobBuildDiagnosisError = "";
          if (!marketScanGoalUserSet) {
            const hasIssues = Array.isArray(res.issues) && res.issues.length > 0;
            marketScanGoal = hasIssues ? "auto_fix" : (normalizeUiShopperGoal(res.topGoal) || "max_dps");
          }
        } else {
          pobBuildDiagnosisError = (res && res.error) || "Build diagnosis unavailable";
        }
      } catch (e) {
        if (pobBuildDiagnosisLoadingKey !== reqKey) return;
        pobBuildDiagnosisError = String(e || "Build diagnosis failed");
      } finally {
        if (pobBuildDiagnosisLoadingKey === reqKey) pobBuildDiagnosisLoadingKey = "";
        if (ctx.state.activeTab === "gear") {
          renderUpgradeAdvisor(computeGearSummary());
        }
      }
    }

    function formatAttrCeilingsTooltip(slotName, charLvl) {
      const applied = (marketScanResult && marketScanResult.appliedAttrCeilings && typeof marketScanResult.appliedAttrCeilings === "object")
        ? marketScanResult.appliedAttrCeilings : null;
      const diagMap = (pobBuildDiagnosis && pobBuildDiagnosis.defaultAttrCeilings && typeof pobBuildDiagnosis.defaultAttrCeilings === "object")
        ? pobBuildDiagnosis.defaultAttrCeilings : null;
      const slotC = (diagMap && slotName && diagMap[slotName])
        || (diagMap && (diagMap.lvlMax != null || diagMap.strMax != null || diagMap.dexMax != null || diagMap.intMax != null) ? diagMap : null)
        || applied;
      const pm = (ctx.pobSheet && ctx.pobSheet.metrics) ? ctx.pobSheet.metrics : null;
      const lvl = (slotC && (slotC.lvlMax ?? slotC.maxReqLevel ?? slotC.lvl)) ?? charLvl;
      const str = (slotC && (slotC.strMax ?? slotC.maxReqStr ?? slotC.str)) ?? (pm ? Math.max(0, Math.floor(Number(pm.str || 0))) : null);
      const dex = (slotC && (slotC.dexMax ?? slotC.maxReqDex ?? slotC.dex)) ?? (pm ? Math.max(0, Math.floor(Number(pm.dex || 0))) : null);
      const intel = (slotC && (slotC.intMax ?? slotC.maxReqInt ?? slotC.int)) ?? (pm ? Math.max(0, Math.floor(Number(pm.intel || 0))) : null);
      const parts = [];
      if (lvl != null && Number(lvl) > 0) parts.push(`Lvl ${lvl}`);
      if (str != null && Number(str) >= 0) parts.push(`Str ${str}`);
      if (dex != null && Number(dex) >= 0) parts.push(`Dex ${dex}`);
      if (intel != null && Number(intel) >= 0) parts.push(`Int ${intel}`);
      const base = parts.length ? `Max Req: ${parts.join(" · ")}` : "Enforce safe Str/Dex/Int & level ceilings so listings never brick your build";
      return (slotC && slotC.note) ? `${base} (${slotC.note})` : base;
    }

    async function updatePobCombatConfig(patch) {
      if (!ctx.isLocalBridge) return;
      const mySeq = ++pobCfgReqSeq;
      const bar = document.getElementById("pobConfigPopover") || document.getElementById("gearVitalsStrip");
      if (bar) bar.style.opacity = "0.72";
      try {
        const res = await (await ctx.apiFetch("/api/calc/config", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify(patch)
        })).json();
        if (mySeq !== pobCfgReqSeq) return;
        if (res && res.ok) {
          if (res.sheet) ctx.pobSheet = res.sheet;
          if (typeof res.weaknessNote === "string") ctx.pobWeaknessNote = res.weaknessNote;
          const st = await (await ctx.apiFetch("/api/calc/status", { cache: "no-store" })).json().catch(() => null);
          if (mySeq !== pobCfgReqSeq) return;
          if (st && st.ok) ctx.pobEngineStatus = st;
          ctx.invalidatePobCaches();
          renderGear();
          ctx.renderOverview();
          if (ctx.treeState && ctx.treeState.showNodePower) ctx.ensurePobNodePower(true);
          refreshActiveCompareIfNeeded();
          ctx.showToast(patch.reset ? "PoB2 combat config reset to smart Act defaults" : "Updated PoB2 combat configuration");
        } else if (res && res.error) {
          ctx.showToast(`PoB2 config error: ${res.error}`);
        }
      } catch (e) {
        if (mySeq === pobCfgReqSeq) ctx.showToast(`PoB2 config error: ${e}`);
      } finally {
        if (mySeq === pobCfgReqSeq && bar) bar.style.opacity = "";
      }
    }

    async function ensurePobSlotAdvisor(force = false) {
      if (!ctx.isLocalBridge || !ctx.pobEngineStatus.ready) return;
      const mode = ctx.state.advisorMode || "balanced";
      const budgetKey = ctx.state.tradeBudget || "15ex";
      const reqKey = `${ctx.pobEngineStatus.stateHash || "init"}|${mode}|${budgetKey}`;
      if (!force && (pobSlotAdvisorKey === reqKey || pobSlotAdvisorLoadingKey === reqKey)) return;
      pobSlotAdvisorLoadingKey = reqKey;
      pobSlotAdvisorError = "";
      renderUpgradeAdvisor(computeGearSummary());
      try {
        const qs = new URLSearchParams({ mode });
        const mp = budgetToMaxPriceEx(budgetKey);
        if (mp != null) qs.set("maxPrice", String(mp));
        const res = await (await ctx.apiFetch(`/api/calc/advisor/slots?${qs}`, { cache: "no-store" })).json();
        if (pobSlotAdvisorLoadingKey !== reqKey) return;
        if (res && res.ok && res.advisor) {
          pobSlotAdvisor = res.advisor;
          pobSlotAdvisorKey = reqKey;
          pobSlotAdvisorError = "";
          if (res.diagnosis && res.diagnosis.ok) {
            pobBuildDiagnosis = res.diagnosis;
            pobBuildDiagnosisKey = (ctx.pobEngineStatus && ctx.pobEngineStatus.stateHash) || "init";
          }
        } else {
          pobSlotAdvisorError = (res && res.error) || "Slot advisor unavailable";
        }
      } catch (e) {
        if (pobSlotAdvisorLoadingKey !== reqKey) return;
        pobSlotAdvisorError = String(e || "Slot advisor failed");
      } finally {
        if (pobSlotAdvisorLoadingKey === reqKey) pobSlotAdvisorLoadingKey = "";
        renderGear();
        ctx.renderOverview();
      }
    }

    async function ensurePobUniqueAdvisor(force = false) {
      if (!ctx.isLocalBridge || !ctx.pobEngineStatus.ready) return;
      const effLvl = Number((ctx.pobSheet && ctx.pobSheet.level) || ctx.state.level || 1);
      const reqKey = `${ctx.pobEngineStatus.stateHash || "init"}|${effLvl}`;
      if (!force && (pobUniqueAdvisorKey === reqKey || pobUniqueAdvisorLoadingKey === reqKey)) return;
      pobUniqueAdvisorLoadingKey = reqKey;
      pobUniqueAdvisorError = "";
      renderUpgradeAdvisor(computeGearSummary());
      try {
        const res = await (await ctx.apiFetch(`/api/calc/advisor/uniques?limit=18`, { cache: "no-store" })).json();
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
      const pobSlot = ctx.toPobSlotName(uiSlotKey);
      if (!ctx.isLocalBridge || !ctx.pobEngineStatus.ready || !pobSlot || ctx.isUtilitySlot(uiSlotKey)) return;
      const mode = ctx.state.advisorMode || "balanced";
      const budgetKey = ctx.state.tradeBudget || "15ex";
      const cacheKey = `${ctx.pobEngineStatus.stateHash || "init"}|${pobSlot}|${mode}|${budgetKey}`;
      if (pobSlotWeightsCache.has(cacheKey)) return;
      pobSlotWeightsCache.set(cacheKey, { loading: true });
      try {
        const qs = new URLSearchParams({ slot: pobSlot, mode });
        const mp = budgetToMaxPriceEx(budgetKey);
        if (mp != null) qs.set("maxPrice", String(mp));
        const res = await (await ctx.apiFetch(`/api/calc/slot-weights?${qs}`, { cache: "no-store" })).json();
        if (res && res.ok) {
          pobSlotWeightsCache.set(cacheKey, res);
          renderGear();
          if (ctx.state.activeTab === "overview") ctx.renderOverview();
        } else {
          pobSlotWeightsCache.delete(cacheKey);
        }
      } catch (_) {
        pobSlotWeightsCache.delete(cacheKey);
      }
    }

    // -------------------------------------------------------------------------
    // GEAR SUMMARY & ITEM STAT HELPERS
    // -------------------------------------------------------------------------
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
      if (ctx.isArcMercBuild()) {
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

      if (ctx.state.checked.a1_beira) coldRes += 10;
      if (ctx.state.checked.a2_spires) lightRes += 10;
      if (ctx.state.checked.a3_blackjaw) fireRes += 10;
      if (ctx.state.checked.a4_kin) lightRes += 10;
      if (ctx.state.checked.a1_freythorn) spirit += 30;
      if (ctx.state.checked.a3_ignagduk) spirit += 30;
      if (ctx.state.checked.a5_skull) spirit += 40;

      const effGear = ctx.getEffectiveGearMap();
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

      // Prefer literal Act-penalized Path of Building 2 totals whenever the engine is synced
      const pm = ctx.pobSheet && ctx.pobSheet.metrics ? ctx.pobSheet.metrics : null;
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
      const lvl = ctx.state.level || 1;
      const targetRes = getTargetEleRes(lvl);

      if (ctx.pobWeaknessNote) {
        warnings.push(ctx.pobWeaknessNote);
      } else if (equippedCount > 0) {
        if (coldRes < Math.min(25, targetRes - 15)) warnings.push(`Cold Res is ${coldRes}% — upgrade Helmet or Ring for Cold Res.`);
        if (effGear.Boots && !moveSpeed) warnings.push(`Equipped Boots have 0% Move Speed — grab 15–25% MS boots.`);
      }
      if (equippedCount > 0 && ctx.isArcMercBuild() && lvl >= 14 && !hasManaLeech && !hasManaOnHit) {
        warnings.push(`No Physical Mana Leech on Ring/Gloves yet — 1 line solves attack mana sustain!`);
      }

      return {
        equippedCount, fireRes, coldRes, lightRes, chaosRes, charmRes, spirit, moveSpeed, hasRandomMoveSpeed,
        totalGearLife, hasManaLeech, hasLifeLeech, hasManaOnHit, manaLeechSlots, lifeLeechSlots, manaOnKillSlots,
        nextSpiritTier: nextSp.tier, nextSpiritBuff: nextSp.buff, spiritNeeded: Math.max(0, nextSp.tier - spirit),
        targetRes,
        xbowDps: pm ? pm.combinedDps : (effGear.Weapon ? effGear.Weapon.totalDps : 0),
        warnings, weaknessNote: ctx.pobWeaknessNote || warnings[0] || ""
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
      const pobSlot = ctx.toPobSlotName(uiSlotKey);
      if (!pobSlot || !pobSlotAdvisor || !Array.isArray(pobSlotAdvisor.slots)) return null;
      return pobSlotAdvisor.slots.find(s => s.slotName === pobSlot) || null;
    }

    // -------------------------------------------------------------------------
    // GEAR VITALS STRIP & POB2 COMBAT CONFIG POPOVER
    // -------------------------------------------------------------------------
    function renderPobConfigBar() {
      const strip = document.getElementById("gearVitalsStrip");
      const pop = document.getElementById("pobConfigPopover");
      const toggleBtn = document.getElementById("pobConfigToggleBtn");
      const countBadge = document.getElementById("pobConfigCountBadge");
      const impCfgPill = document.getElementById("pobImportedCfgPill");
      const icons = window.ARC_ICONS || {};
      computeGearSummary();
      const sheet = ctx.pobSheet;
      const pm = sheet && sheet.metrics ? sheet.metrics : null;
      const impState = ctx.pobImportState;
      const impCfgObj = (impState && impState.importedConfigInputs && typeof impState.importedConfigInputs === "object")
        ? impState.importedConfigInputs : null;
      const impCfgEntries = impCfgObj
        ? Object.entries(impCfgObj).filter(([, v]) => v !== false && v !== null && v !== undefined && v !== "")
        : [];
      const customModsRaw = (impState && typeof impState.customMods === "string") ? impState.customMods.trim() : "";
      const hasImportedPobCfg = impCfgEntries.length > 0 || customModsRaw.length > 0;
      if (impCfgPill) {
        if (hasImportedPobCfg) {
          impCfgPill.style.display = "inline-flex";
          impCfgPill.textContent = impCfgEntries.length > 0
            ? `Imported PoB2 Config (${impCfgEntries.length}${customModsRaw ? " + Mods" : ""})`
            : "Imported Custom Mods Active";
          impCfgPill.style.cursor = "pointer";
          impCfgPill.onclick = () => { ctx.pobConfigOpen = !ctx.pobConfigOpen; renderPobConfigBar(); };
        } else {
          impCfgPill.style.display = "none";
        }
      }

      if (strip) {
        const hasLoadedChar = typeof ctx.hasLoadedCharacter === "function" ? ctx.hasLoadedCharacter() : true;
        if (!ctx.pobEngineStatus.ready && ctx.pobEngineStatus.booting) {
          strip.innerHTML = `<span class="pill pill-amber pill-xs">PoB2 Booting…</span><span class="dim">Warming up embedded Path of Building 2 LuaJIT VM (~3s)</span>`;
        } else if (!ctx.pobEngineStatus.ready && ctx.pobEngineStatus.error) {
          strip.innerHTML = `<span class="pill pill-red pill-xs">PoB2 Error</span><span class="dim">${ctx.escHtml(ctx.pobEngineStatus.error)}</span>`;
        } else if (!hasLoadedChar) {
          strip.innerHTML = `<span class="dps-inline-lbl">NO CHARACTER</span><span class="dim">No character loaded — Import Build, Browse Starters, or press F6 + Ctrl+C</span>`;
        } else if (pm) {
          const bossInfo = ctx.getBossDpsInfo(sheet);
          const manaInfo = ctx.getManaSustainInfo(sheet);
          const spInfo = ctx.getStrictSpiritInfo(sheet);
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
            <span class="gv-item num" title="${ctx.escHtml(sheet.clearSkillName || "Clear")} (${pm.speed.toFixed(2)} APS · ${Math.round(pm.hitChance)}% hit)">
              <span class="dps-inline-lbl">${ctx.escHtml((sheet.clearSkillName || "CLEAR").toUpperCase())}:</span>
              <b style="color:var(--gold-bright);">${ctx.fmtPobNum(pm.combinedDps)}</b>
            </span>
            ${bossInfo ? `<span class="gv-sep"></span><span class="gv-item num" title="${ctx.escHtml(bossInfo.tip)}"><span class="dps-inline-lbl">BOSS:</span><b style="color:#f0a473;">${ctx.fmtPobNum(bossInfo.dps)}</b>${bossInfo.sub ? `<span class="dim" style="font-size:10px;">(${ctx.escHtml(bossInfo.sub)})</span>` : ""}</span>` : ""}
            <span class="gv-sep"></span>
            <span class="gv-item num" title="Life ${pm.life}${pm.energyShield ? ` · ES ${pm.energyShield}` : ""}${pm.ward ? ` · Ward ${pm.ward}` : ""} · Evade ${pm.evadeChance}% · Worst Max Hit ${pm.worstMaxHitType} ${pm.worstMaxHit}">
              <span class="dim">eHP</span> <b>${ctx.fmtPobNum(pm.totalEhp)}</b>
              <span class="dim">·</span>
              <span style="color:${pm.worstMaxHit < 1000 ? "var(--crimson-bright)" : "var(--text)"};">${ctx.escHtml(pm.worstMaxHitType)} ${pm.worstMaxHit}</span>
            </span>
            <span class="gv-sep"></span>
            <span class="gv-item num" title="Act-Penalized Resistances (Fire / Cold / Light / Chaos)">
              <span style="color:${rColor(pm.fireRes, pm.fireResMax || 75)}">F${pm.fireRes}</span>
              <span style="color:${rColor(pm.coldRes, pm.coldResMax || 75)}">C${pm.coldRes}</span>
              <span style="color:${rColor(pm.lightRes, pm.lightResMax || 75)}">L${pm.lightRes}</span>
              <span style="color:${pm.chaosRes >= 20 ? "var(--sage-bright)" : "var(--text-2)"}">Ch${pm.chaosRes}</span>
            </span>
            <span class="gv-sep"></span>
            <span class="gv-item num" title="${ctx.escHtml(manaTip)}"><span class="dim">Mana</span> <b style="color:${manaColor};">${ctx.escHtml(manaTxt)}</b></span>
            <span class="gv-sep"></span>
            <span class="gv-item num" title="${ctx.escHtml(spInfo.warning || `Strict Spirit Free: ${spInfo.free}/${spInfo.total}`)}">${icons.spirit || ""}<b style="color:${spColor};">${spInfo.free}/${spInfo.total}</b></span>
            <span class="gv-sep"></span>
            <span class="gv-item num" style="font-size:10.5px;color:var(--text-2);" title="Attributes vs Requirements (STR / DEX / INT)">
              <span style="${attrDef(pm.str, pm.reqStr)}">S${pm.str}</span>/<span style="${attrDef(pm.dex, pm.reqDex)}">D${pm.dex}</span>/<span style="${attrDef(pm.intel, pm.reqInt)}">I${pm.intel}</span>
            </span>
          `;
        } else {
          strip.innerHTML = `<span class="dps-inline-lbl">POB2 LIVE</span><span class="dim">Scan gear with F6 + Ctrl+C or import a PoB2 build in Sync Center</span>`;
        }
      }

      const cfg = (sheet && sheet.config) || {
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
        toggleBtn.classList.toggle("btn-brass", ctx.pobConfigOpen || activeOverridesCount > 0);
        toggleBtn.setAttribute("aria-expanded", String(ctx.pobConfigOpen));
      }
      if (!pop) return;
      if (!ctx.pobConfigOpen) {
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
            ${impCfgEntries.length ? `<div class="pob-imported-cfg-chips">${impCfgEntries.slice(0, 8).map(([k, v]) => `<span class="pob-imp-chip">${ctx.escHtml(formatPobConfigKey(k))}${typeof v === "boolean" ? "" : `: ${ctx.escHtml(String(v))}`}</span>`).join("")}${impCfgEntries.length > 8 ? `<span class="dim">+${impCfgEntries.length - 8} more</span>` : ""}</div>` : ""}
            ${customModsRaw ? `<details class="pob-custom-mods-preview"><summary>Imported Custom Modifiers (${customModsRaw.split(/\r?\n/).filter(Boolean).length} line${customModsRaw.split(/\r?\n/).filter(Boolean).length === 1 ? "" : "s"})</summary><pre class="pob-custom-mods-pre">${ctx.escHtml(customModsRaw)}</pre></details>` : ""}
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
      if (closeBtn) closeBtn.onclick = () => { ctx.pobConfigOpen = false; renderPobConfigBar(); };
    }

    // -------------------------------------------------------------------------
    // CONVERSATIONAL SMART ITEM SHOPPER & POB2 UPGRADE ADVISOR
    // -------------------------------------------------------------------------
    function currentMarketScanSig(slotOverride) {
      const effSlot = slotOverride || marketScanSlot || "";
      return JSON.stringify({
        prompt: (marketScanPrompt || "").trim(),
        slot: effSlot,
        goal: marketScanGoal || "auto_fix",
        targetIssueId: marketScanTargetIssueId || "",
        jewelBase: /^jewel/i.test(effSlot) ? (marketScanJewelBase || "auto") : "",
        levelMode: marketScanLevelMode,
        budget: marketScanBudget,
        minGain: Number(marketScanMinGain) || 0,
        sort: marketScanSort || "gain",
        requireFit: !!marketScanRequireFit,
        applyAttrCeilings: !!marketScanApplyAttrCeilings,
        fairSockets: !!marketScanFairSockets,
        autoMaxQuality: !!marketScanAutoMaxQuality,
        nonUnique: !!marketScanNonUnique,
        instantOnly: !!marketScanInstantOnly,
        excludeCorrupted: !!marketScanExcludeCorrupted,
        unlockMods: marketScanUnlockMods,
        stateHash: (ctx.pobEngineStatus && ctx.pobEngineStatus.stateHash) || ""
      });
    }

    function computeLiveShopperChips() {
      const chips = [];
      const sheet = ctx.pobSheet;
      const m = (sheet && sheet.metrics) ? sheet.metrics : null;
      const budgetLabel = marketScanBudget === "any" ? "15ex" : marketScanBudget;
      const advSlots = (pobSlotAdvisor && Array.isArray(pobSlotAdvisor.slots)) ? pobSlotAdvisor.slots : [];

      // Pick a good non-unique armour/jewellery slot for resistance fixes (prefer weakest non-weapon Rare slot)
      const defSlotEntry = advSlots.find(s => !/^Weapon\s*[12]$/i.test(s.slotName || "") && !s.isUnique);
      const defSlotWord = defSlotEntry ? (defSlotEntry.slotName === "Body Armour" ? "chest" : defSlotEntry.slotName.toLowerCase()) : "ring";
      const preferEs = Boolean(m && (m.isChaosInoculation || Number(m.energyShield || 0) > Number(m.life || 0)));
      const defStatWord = preferEs ? "energy shield" : "life";
      const chestIsUnique = Boolean(
        sheet && sheet.equippedSlots && sheet.equippedSlots["Body Armour"]
        && String(sheet.equippedSlots["Body Armour"].rarity || "").toUpperCase() === "UNIQUE"
      );

      if (m) {
        const eleGaps = [
          { key: "cold", name: "Cold", cur: Number(m.coldRes || 0), cap: Number(m.coldResMax || 75) },
          { key: "fire", name: "Fire", cur: Number(m.fireRes || 0), cap: Number(m.fireResMax || 75) },
          { key: "lightning", name: "Light", cur: Number(m.lightRes || 0), cap: Number(m.lightResMax || 75) }
        ].filter(r => r.cur < r.cap - 5).sort((a, b) => (a.cur - a.cap) - (b.cur - b.cap));

        const chaosCur = Number(m.chaosRes || 0);
        const needChaos = !m.isChaosInoculation && chaosCur < 25;
        if (eleGaps.length >= 1 && needChaos) {
          const g0 = eleGaps[0];
          chips.push({
            tone: "warn",
            label: `Fix ${g0.name} (${g0.cur}%) + Chaos (${chaosCur}%)`,
            prompt: `${defSlotWord} with ${g0.key} and chaos res and ${defStatWord} under ${budgetLabel}`
          });
        } else if (eleGaps.length >= 2) {
          chips.push({
            tone: "warn",
            label: `Fix ${eleGaps[0].name} (${eleGaps[0].cur}%) + ${eleGaps[1].name} (${eleGaps[1].cur}%)`,
            prompt: `${defSlotWord} with ${eleGaps[0].key} and ${eleGaps[1].key} res and ${defStatWord} under ${budgetLabel}`
          });
        } else if (eleGaps.length === 1) {
          const g0 = eleGaps[0];
          chips.push({
            tone: "warn",
            label: `Cap ${g0.name} Res (${g0.cur}%)`,
            prompt: `${defSlotWord} with ${g0.key} res and ${defStatWord} under ${budgetLabel}`
          });
        } else if (needChaos) {
          chips.push({
            tone: "warn",
            label: `Boost Chaos Res (${chaosCur}%)`,
            prompt: `${defSlotWord} with chaos res and ${defStatWord} under ${budgetLabel}`
          });
        }

        if (Number(m.moveSpeedPct || 0) < 20) {
          chips.push({
            tone: "util",
            label: `Boots 25%+ MS`,
            prompt: `boots with 25% move speed and ${defStatWord} under ${budgetLabel}`
          });
        }
        // Bug 10: Prefer spiritUnreservedStrict over legacy spiritUnreserved; avoid Unique Chest!
        const strictFreeSpirit = m.spiritUnreservedStrict != null
          ? Number(m.spiritUnreservedStrict)
          : (m.spiritUnreserved != null ? Number(m.spiritUnreserved) : 0);
        if (strictFreeSpirit <= 10) {
          const spSlot = chestIsUnique ? "amulet" : "chest";
          chips.push({
            tone: "util",
            label: chestIsUnique ? `+Spirit Amulet` : `+Spirit Chest`,
            prompt: `${spSlot} with spirit and ${defStatWord} under ${budgetLabel}`
          });
        }
        const manaNetVal = m.manaSustainNet != null
          ? Number(m.manaSustainNet)
          : (ctx.getManaSustainInfo(sheet) ? ctx.getManaSustainInfo(sheet).net : 0);
        if (manaNetVal < -10) {
          chips.push({
            tone: "util",
            label: `Mana Sustain Ring`,
            prompt: `ring with mana regen and ${defStatWord} under ${budgetLabel}`
          });
        }
      }

      const topRareSlot = advSlots.find(s => !s.isUnique) || advSlots[0];
      const topSlot = topRareSlot ? topRareSlot.slotName : (marketScanSlot || "Weapon 1");
      chips.push({
        tone: "dps",
        label: `Best ${topSlot} Upgrade`,
        slot: topSlot,
        prompt: ""
      });
      const secondRare = advSlots.find(s => s.slotName !== topSlot && !s.isUnique) || (advSlots[1] && advSlots[1].slotName !== topSlot ? advSlots[1] : null);
      const secondSlot = secondRare ? secondRare.slotName : null;
      if (secondSlot) {
        chips.push({
          tone: "util",
          label: `Upgrade ${secondSlot}`,
          slot: secondSlot,
          prompt: ""
        });
      } else {
        const arch = ctx.detectVendorArchetype();
        const archChip = arch === "minion"
          ? { label: `Minion Sceptre`, prompt: `sceptre with minion skills and spirit under ${budgetLabel}` }
          : (arch === "caster"
            ? { label: `+Skill Spell Weapon`, prompt: `wand with spell skills and cast speed under ${budgetLabel}` }
            : { label: `${preferEs ? "ES" : "Life"} + Res Amulet`, prompt: `amulet with ${defStatWord} and elemental resistance under ${budgetLabel}` });
        chips.push({ tone: "util", ...archChip });
      }

      return chips.slice(0, 6);
    }

    function openShopperItemInCraftLab(it) {
      if (!it || !it.itemRaw) return;
      selectedPaperdollSlot = null;
      const parsed = ctx.parsePoE2Item(it.itemRaw);
      if (!parsed) {
        ctx.showToast("Could not parse listing text for Craft Lab");
        return;
      }
      parsed.raw = it.itemRaw;
      const shopSlot = it.slotName || (marketScanResult && marketScanResult.slot) || marketScanSlot || "";
      if (shopSlot) parsed._targetSlotName = ctx.toPobSlotName(shopSlot) || String(shopSlot).trim();
      parsed.headline = `Market Pick: ${it.itemName || parsed.displayName}`;
      parsed.verdictColor = "var(--sage-bright)";
      pobInspectorSlotIdx = 0;
      ctx.state.lastEvaluated = parsed;
      ctx.state.inspectorTab = "craft";
      ctx.resetCraftLabCache(true);
      ctx.saveState();
      renderGear();
      ctx.ensureCraftAnalysis(true);
      if (!parsed.unidentified && ctx.isLocalBridge) {
        fetchPobCompareAsync(parsed, false, parsed._targetSlotName || null);
      }
      const pane = document.getElementById("inspTabBar") || document.getElementById("inspCraftPane");
      if (pane && typeof pane.scrollIntoView === "function") {
        pane.scrollIntoView({ behavior: "smooth", block: "nearest" });
      }
      ctx.showToast(`Loaded "${it.itemName || "listing"}" into Craft Lab`);
    }

    async function runMarketUpgradeScan(promptOverride) {
      if (!ctx.isLocalBridge || !ctx.pobEngineStatus.ready || marketScanLoading) return;
      if (typeof promptOverride === "string") {
        marketScanPrompt = promptOverride;
      }
      const seq = ++marketScanSeq;
      const charLvl = Number((ctx.pobSheet && ctx.pobSheet.level) || ctx.state.level || 1);
      const defaultSlot = (pobSlotAdvisor && Array.isArray(pobSlotAdvisor.slots) && pobSlotAdvisor.slots[0])
        ? pobSlotAdvisor.slots[0].slotName
        : "Weapon 1";
      const slot = marketScanSlot || defaultSlot;
      marketScanSlot = slot;

      let maxReqLevel = null;
      if (marketScanLevelMode === "now") maxReqLevel = charLvl;
      else if (marketScanLevelMode === "plus3") maxReqLevel = Math.min(100, charLvl + 3);
      else if (marketScanLevelMode === "plus5") maxReqLevel = Math.min(100, charLvl + 5);

      const effGoal = marketScanGoal || "auto_fix";
      const payload = {
        slot,
        mode: goalToLegacyMode(effGoal),
        goal: effGoal,
        minGainPct: Number(marketScanMinGain) || 0,
        requireFit: !!marketScanRequireFit,
        applyAttrCeilings: !!marketScanApplyAttrCeilings,
        fairSockets: !!marketScanFairSockets,
        autoMaxQuality: !!marketScanAutoMaxQuality,
        nonUniqueOnly: !!marketScanNonUnique,
        instantBuyoutOnly: !!marketScanInstantOnly,
        excludeCorrupted: !!marketScanExcludeCorrupted,
        sortBy: marketScanSort || "gain",
        maxCandidates: 10
      };
      if (marketScanTargetIssueId) payload.targetIssueId = marketScanTargetIssueId;
      if (Array.isArray(marketScanUnlockMods) && marketScanUnlockMods.length > 0) {
        const unlockFilters = splitUnlockFiltersForPayload(marketScanUnlockMods);
        if (unlockFilters.wantedMods.length > 0) {
          payload.wantedMods = unlockFilters.wantedMods;
        }
        if (unlockFilters.minSpirit != null) {
          payload.minSpirit = unlockFilters.minSpirit;
        }
      }
      if (/^jewel/i.test(slot) && marketScanJewelBase && marketScanJewelBase !== "auto") {
        payload.jewelBase = marketScanJewelBase;
      }
      const trimmedPrompt = (marketScanPrompt || "").trim();
      if (trimmedPrompt) payload.prompt = trimmedPrompt;
      if (maxReqLevel != null) payload.maxReqLevel = maxReqLevel;
      const mktBudgetSpec = parseBudgetSpec(marketScanBudget);
      if (!mktBudgetSpec.any) {
        payload.maxPrice = mktBudgetSpec.amount;
        payload.maxPriceCurrency = mktBudgetSpec.currency;
        if (mktBudgetSpec.currency === "exalted") {
          payload.maxPriceEx = mktBudgetSpec.amount;
        }
      }

      marketScanLoading = true;
      marketScanError = "";
      renderUpgradeAdvisor(computeGearSummary());
      try {
        const res = await (await ctx.apiFetch("/api/calc/market-upgrades", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify(payload)
        })).json();
        if (seq !== marketScanSeq) return;
        marketScanResult = res;
        if (res && res.diagnosis && res.diagnosis.ok) {
          pobBuildDiagnosis = res.diagnosis;
          pobBuildDiagnosisKey = (ctx.pobEngineStatus && ctx.pobEngineStatus.stateHash) || "init";
        }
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

    function renderUpgradeAdvisor(sum) {
      const card = document.getElementById("upgradeAdvisorCard");
      if (!card) return;

      const viewMode = ["slots", "market", "uniques", "augments"].includes(ctx.state.advisorView) ? ctx.state.advisorView : "slots";
      const advMode = ctx.state.advisorMode || "balanced";
      const budgetKey = ctx.state.tradeBudget || "15ex";

      // Consolidated 4-tab Upgrade Advisor: Slot Upgrades · Item Shopper · Uniques · Runes & Anoints
      const viewPills = [
        { k: "slots", lbl: "Slot Upgrades" },
        { k: "market", lbl: "Item Shopper" },
        { k: "uniques", lbl: "Uniques" },
        { k: "augments", lbl: "Runes & Anoints" }
      ].map(v => `<button type="button" class="seg-btn ${viewMode === v.k ? "active" : ""}" data-adv-view="${v.k}">${ctx.escHtml(v.lbl)}</button>`).join("");

      // Kick off lazy local PoB2 advisor computation (and passive Build Diagnosis on Item Shopper — NEVER auto-fires Trade 2!)
      if ((ctx.state.activeTab === "gear" || ctx.state.activeTab === "overview") && ctx.pobEngineStatus.ready) {
        const dKey = ctx.pobEngineStatus.stateHash || "init";
        if (ctx.state.activeTab === "gear" && viewMode === "market") {
          if (pobBuildDiagnosisKey !== dKey && pobBuildDiagnosisLoadingKey !== dKey && !pobBuildDiagnosisError) {
            ensurePobBuildDiagnosis(false);
          }
        } else if (ctx.state.activeTab === "gear" && viewMode === "uniques") {
          const effLvl = Number((ctx.pobSheet && ctx.pobSheet.level) || ctx.state.level || 1);
          const uKey = `${dKey}|${effLvl}`;
          if (pobUniqueAdvisorKey !== uKey && pobUniqueAdvisorLoadingKey !== uKey && !pobUniqueAdvisorError) {
            ensurePobUniqueAdvisor(false);
          }
        } else if (ctx.state.activeTab === "gear" && viewMode === "augments") {
          const rKey = `${dKey}|${advMode}`;
          if (pobRuneAdvisorKey !== rKey && pobRuneAdvisorLoadingKey !== rKey && !pobRuneAdvisorError) {
            ensurePobRuneAdvisor(false);
          }
          if (pobAnointAdvisorKey !== rKey && pobAnointAdvisorLoadingKey !== rKey && !pobAnointAdvisorError) {
            ensurePobAnointAdvisor(false);
          }
        } else if (viewMode !== "market") {
          const sKey = `${dKey}|${advMode}|${budgetKey}`;
          if (pobSlotAdvisorKey !== sKey && pobSlotAdvisorLoadingKey !== sKey && !pobSlotAdvisorError) {
            ensurePobSlotAdvisor(false);
          }
        }
      }

      let bodyHtml = "";
      const shopperItemsByKey = new Map();
      const activeErr = viewMode === "market" ? marketScanError
        : (viewMode === "uniques" ? pobUniqueAdvisorError
          : (viewMode === "augments" ? (pobRuneAdvisorError || pobAnointAdvisorError) : pobSlotAdvisorError));
      const errBannerHtml = activeErr
        ? `<div class="pob-warn-box" style="margin-bottom:6px;">${ctx.ico("warn")} ${ctx.escHtml(activeErr)}</div>`
        : "";
      if (!ctx.pobEngineStatus.ready) {
        bodyHtml = `<div class="subbox muted" style="text-align:center;">Waiting for embedded Path of Building 2 engine to finish booting…</div>`;
      } else if (viewMode === "market") {
        const charLvl = Number((ctx.pobSheet && ctx.pobSheet.level) || ctx.state.level || 1);
        const activeSlotsList = (ctx.pobSheet && Array.isArray(ctx.pobSheet.activeSlots)) ? ctx.pobSheet.activeSlots : [];
        const slotChoices = ["Weapon 1"];
        if (!(ctx.pobSheet && ctx.pobSheet.weapon2Locked)) slotChoices.push("Weapon 2");
        slotChoices.push("Weapon 1 Swap", "Weapon 2 Swap", "Helmet", "Body Armour", "Gloves", "Boots", "Amulet", "Ring 1", "Ring 2");
        if (activeSlotsList.includes("Ring 3")) slotChoices.push("Ring 3");
        slotChoices.push("Belt", "Jewel", "Flask 1", "Flask 2", "Charm 1", "Charm 2", "Charm 3");
        if (!marketScanSlot || !slotChoices.includes(marketScanSlot)) {
          const prioSlot = (pobSlotAdvisor && Array.isArray(pobSlotAdvisor.slots) && pobSlotAdvisor.slots[0])
            ? pobSlotAdvisor.slots[0].slotName : "Weapon 1";
          marketScanSlot = slotChoices.includes(prioSlot) ? prioSlot : "Weapon 1";
        }
        const mktScopeStale = Boolean(marketScanResult && marketScanLastSig && currentMarketScanSig(marketScanSlot) !== marketScanLastSig);
        const fairCompareOn = Boolean(marketScanFairSockets || marketScanAutoMaxQuality);
        const advFiltersSummary = `Min +${marketScanMinGain}% · ${marketScanSort === "value" ? "Best Value" : "Best Gain"} · ${marketScanRequireFit ? "Fit" : "Any Fit"}${!marketScanNonUnique ? " · +Uniques" : ""}`;
        const quickChips = computeLiveShopperChips();
        const isJewelSlot = /^jewel/i.test(marketScanSlot);
        const recJewelBase = (marketScanResult && marketScanResult.recommendedJewelBase) ? String(marketScanResult.recommendedJewelBase) : "";
        const attrCeilingsTip = formatAttrCeilingsTooltip(marketScanSlot, charLvl);

        // 1. Build Diagnosis Strip (auto-fetched via GET /api/calc/build-diagnosis)
        const diagIssues = (pobBuildDiagnosis && pobBuildDiagnosis.ok && Array.isArray(pobBuildDiagnosis.issues))
          ? pobBuildDiagnosis.issues : [];
        let diagStripHtml = "";
        if (pobBuildDiagnosisLoadingKey && !pobBuildDiagnosis) {
          diagStripHtml = `<div class="shopper-diag-strip"><span class="dim" style="font-size:11px;">Diagnosing build resistances, Spirit, attributes &amp; sustain in PoB2…</span></div>`;
        } else if (pobBuildDiagnosis && pobBuildDiagnosis.ok) {
          const healthScoreNum = Number.isFinite(Number(pobBuildDiagnosis.healthScore)) ? Math.round(Number(pobBuildDiagnosis.healthScore)) : null;
          const healthTone = healthScoreNum == null ? "" : (healthScoreNum >= 85 ? "pill-green" : (healthScoreNum >= 60 ? "pill-amber" : "pill-red"));
          if (diagIssues.length === 0) {
            diagStripHtml = `
              <div class="shopper-diag-strip is-healthy">
                <div class="shopper-diag-pass">
                  <span class="shopper-diag-pass-ico">${ctx.ico("shieldCheck")}</span>
                  <span>All Core Checks Passing</span>
                  ${healthScoreNum != null ? `<span class="pill ${healthTone} pill-xs num">${healthScoreNum}%</span>` : ""}
                </div>
                <div style="display:flex;align-items:center;gap:6px;margin-left:auto;flex-wrap:wrap;">
                  <button id="diagShopMaxDpsBtn" type="button" class="btn btn-sm btn-brass">Shop Max DPS</button>
                  <button id="diagRefreshBtn" type="button" class="btn btn-sm btn-ghost" title="Re-run PoB2 Build Diagnosis" ${pobBuildDiagnosisLoadingKey ? "disabled" : ""}>${ctx.ico("refresh")}</button>
                </div>
              </div>
            `;
          } else {
            const issuePillsHtml = diagIssues.map((iss, idx) => {
              const sevRaw = String(iss.severity || "medium").toLowerCase();
              const sevCls = sevRaw === "critical" ? "is-critical" : (sevRaw === "high" ? "is-high" : "is-medium");
              const isTargeted = Boolean(marketScanTargetIssueId && iss.id && marketScanTargetIssueId === iss.id);
              const isAnointIss = String(iss.kind || "").toLowerCase() === "anoint";
              const bestSlot = (!isAnointIss && Array.isArray(iss.recommendedSlots) && iss.recommendedSlots.length)
                ? iss.recommendedSlots[0] : "";
              const recSlotsStr = Array.isArray(iss.recommendedSlots) && iss.recommendedSlots.length
                ? ` · Slots: ${iss.recommendedSlots.slice(0, 3).join(", ")}` : "";
              const tipTxt = `${iss.detail || iss.label || ""}${recSlotsStr}`;
              const btnLbl = isAnointIss
                ? `${ctx.ico("spark")} Anoint`
                : `${ctx.ico("wrench")} Fix${bestSlot ? ` ${bestSlot}` : ""}`;
              return `<div class="shopper-diag-pill ${sevCls} ${isTargeted ? "is-targeted" : ""}" title="${ctx.escHtml(tipTxt)}">
                <span class="shopper-diag-pill-dot" aria-hidden="true"></span>
                <span class="shopper-diag-pill-txt">${ctx.escHtml(iss.label || iss.kind || "Build Issue")}</span>
                <button type="button" class="shopper-diag-fix-btn" data-diag-fix-idx="${idx}" ${marketScanLoading && !isAnointIss ? "disabled" : ""} title="${isAnointIss ? "Open Runes & Anoints Advisor to instill a notable" : `Auto-configure Shopper for ${bestSlot || "best slot"} & search Trade 2`}">${btnLbl}</button>
              </div>`;
            }).join("");
            diagStripHtml = `
              <div class="shopper-diag-strip">
                <div class="shopper-diag-hdr">
                  <div style="display:flex;align-items:center;gap:6px;flex-wrap:wrap;">
                    <span class="shopper-chips-lbl" style="margin:0;color:var(--gold-bright);">Build Diagnosis</span>
                    ${healthScoreNum != null ? `<span class="pill ${healthTone} pill-xs num">Health ${healthScoreNum}%</span>` : ""}
                    <span class="dim" style="font-size:10.5px;">${diagIssues.length} issue${diagIssues.length === 1 ? "" : "s"} — click <b>Fix</b> to shop PoB2-proven upgrades</span>
                  </div>
                  <button id="diagRefreshBtn" type="button" class="btn btn-sm btn-ghost" style="padding:2px 6px;" title="Re-run PoB2 Build Diagnosis" ${pobBuildDiagnosisLoadingKey ? "disabled" : ""}>${ctx.ico("refresh")}</button>
                </div>
                <div class="shopper-diag-pills">${issuePillsHtml}</div>
              </div>
            `;
          }
        }

        const goalDefs = [
          { k: "auto_fix", lbl: "Auto-Fix", tip: "Prioritize fixing detected build issues (Resists, Spirit, Attrs, Sustain) without breaking the build" },
          { k: "max_dps", lbl: "Max DPS", tip: "Maximize PoB2 Clear & Boss DPS while respecting attribute ceilings" },
          { k: "cap_resists", lbl: "Cap Resists", tip: "Target uncapped Elemental & Chaos resistances first" },
          { k: "fix_spirit", lbl: "Fix Spirit", tip: "Target Spirit headroom to satisfy active Spirit Gem reservations" },
          { k: "max_ehp", lbl: "Max EHP", tip: "Maximize Effective HP, Life, Energy Shield & Worst Max Hit" },
          { k: "fix_sustain", lbl: "Fix Sustain", tip: "Fix negative net Mana or Life regeneration / leech" },
          { k: "balanced", lbl: "Balanced", tip: "Balanced DPS + EHP + Resist upgrade scoring" }
        ];
        const goalLabelMap = Object.fromEntries(goalDefs.map(g => [g.k, g.lbl]));

        const showQuickChips = diagIssues.length === 0 && quickChips.length > 0;
        const bSpecScope = parseBudgetSpec(marketScanBudget);
        const isCustomBScope = !bSpecScope.any && !["5ex", "15ex", "50ex", "1div", "5div"].includes(bSpecScope.key);
        const curValScope = bSpecScope.any ? "" : String(bSpecScope.amount);
        const curUnitScope = bSpecScope.any ? "div" : (bSpecScope.currency === "divine" ? "div" : "ex");

        const scopeHtml = `
          ${diagStripHtml}
          <div class="shopper-prompt-wrap">
            <div class="shopper-prompt-bar">
              <span class="shopper-prompt-ico">${ctx.ico("search")}</span>
              <input id="mktPromptInput" type="text" class="shopper-prompt-input" value="${ctx.escHtml(marketScanPrompt)}" placeholder='Ask Omen: e.g. "ring with fire res and cast speed under 5div" or "+3 minion sceptre under 1div"' autocomplete="off" spellcheck="false" />
              ${marketScanPrompt ? `<button id="mktPromptClearBtn" type="button" class="btn btn-sm btn-ghost shopper-clear-btn" title="Clear request">Clear</button>` : ""}
              <button id="runMarketScanBtn" type="button" class="btn btn-sm btn-brass" ${marketScanLoading ? "disabled" : ""}>${marketScanLoading ? "Shopping Trade 2…" : "Shop Now"}</button>
            </div>
            <div class="shopper-goal-bar" role="group" aria-label="Item Shopper optimization goal">
              <span class="shopper-chips-lbl">Goal:</span>
              ${goalDefs.map(g => `<button type="button" class="shopper-goal-pill ${marketScanGoal === g.k ? "active" : ""}" data-mkt-goal="${g.k}" title="${ctx.escHtml(g.tip)}">${ctx.escHtml(g.lbl)}</button>`).join("")}
            </div>
            ${Array.isArray(marketScanUnlockMods) && marketScanUnlockMods.length ? `<div class="shopper-unlock-filter-pill">
              <span style="display:inline-flex;align-items:center;gap:6px;flex:1;min-width:160px;">${ctx.ico("unlock")} <b>2-Step Unlock Filter:</b> ${ctx.escHtml(marketScanUnlockNote || marketScanUnlockMods.map(w => `${w.label}${w.min != null ? ` ≥${w.min}` : ""}`).join(", "))}</span>
              <button id="mktClearUnlockFilterBtn" type="button" class="btn btn-sm btn-ghost" style="padding:1px 7px;font-size:10.5px;">Clear Filter ×</button>
            </div>` : ""}
            ${showQuickChips ? `<div class="shopper-gap-chips" aria-label="Quick shopping shortcuts">
              <span class="shopper-chips-lbl">Quick Shop:</span>
              ${quickChips.map((ch, ci) => `<button type="button" class="shopper-gap-chip tone-${ch.tone || "util"}" data-shopper-chip="${ci}">${ctx.escHtml(ch.label)}</button>`).join("")}
            </div>` : ""}
          </div>
          <div class="market-scope-bar shopper-scope-compact">
            <div class="shopper-scope-row">
              <label class="market-scope-field">
                <span>Slot</span>
                <select id="mktSlotSel" class="pob-cfg-select">
                  ${slotChoices.map(sl => `<option value="${ctx.escHtml(sl)}" ${marketScanSlot === sl ? "selected" : ""}>${ctx.escHtml(sl)}</option>`).join("")}
                </select>
              </label>
              ${isJewelSlot ? `<label class="market-scope-field" title="Select PoE 2 Jewel base type (Ruby = Str/Life/Armour, Emerald = Dex/Evasion/Speed, Sapphire = Int/ES/Spell)">
                <span>${ctx.ico("gem")} Base</span>
                <select id="mktJewelBaseSel" class="pob-cfg-select">
                  <option value="auto" ${marketScanJewelBase === "auto" ? "selected" : ""}>Auto${recJewelBase ? ` (${ctx.escHtml(recJewelBase)})` : ""}</option>
                  <option value="ruby" ${marketScanJewelBase === "ruby" ? "selected" : ""}>Ruby</option>
                  <option value="emerald" ${marketScanJewelBase === "emerald" ? "selected" : ""}>Emerald</option>
                  <option value="sapphire" ${marketScanJewelBase === "sapphire" ? "selected" : ""}>Sapphire</option>
                </select>
              </label>` : ""}
              <label class="market-scope-field">
                <span>Level</span>
                <select id="mktLvlSel" class="pob-cfg-select">
                  <option value="now" ${marketScanLevelMode === "now" ? "selected" : ""}>Now (≤ Lv ${charLvl})</option>
                  <option value="plus3" ${marketScanLevelMode === "plus3" ? "selected" : ""}>+3 (≤ Lv ${Math.min(100, charLvl + 3)})</option>
                  <option value="plus5" ${marketScanLevelMode === "plus5" ? "selected" : ""}>+5 (≤ Lv ${Math.min(100, charLvl + 5)})</option>
                  <option value="any" ${marketScanLevelMode === "any" ? "selected" : ""}>Any Lv</option>
                </select>
              </label>
              <div class="shopper-budget-cluster">
                <div class="seg-group" role="group" aria-label="Shopper budget presets">
                  ${[["5ex", "≤5 Ex"], ["15ex", "≤15 Ex"], ["50ex", "≤50 Ex"], ["1div", "≤1 Div"], ["5div", "≤5 Div"], ["any", "Any"]].map(([bk, bl]) =>
                    `<button type="button" class="seg-btn ${marketScanBudget === bk ? "active" : ""}" data-mkt-budget="${bk}">${bl}</button>`
                  ).join("")}
                </div>
                <div class="budget-custom-group ${isCustomBScope ? "is-custom" : ""}" title="Custom max budget (up to 500 Div)">
                  <span class="dim" style="font-size:10px;">Max</span>
                  <input id="mktBudgetNum" type="number" min="1" max="${curUnitScope === "div" ? 500 : 50000}" step="1" class="budget-num-input" value="${ctx.escHtml(curValScope)}" placeholder="10" aria-label="Custom budget amount" />
                  <select id="mktBudgetUnit" class="pob-cfg-select" style="padding:1px 4px;font-size:10.5px;" aria-label="Custom budget currency">
                    <option value="ex" ${curUnitScope === "ex" ? "selected" : ""}>Ex</option>
                    <option value="div" ${curUnitScope === "div" ? "selected" : ""}>Div</option>
                  </select>
                </div>
              </div>
            </div>
            <div class="shopper-scope-row shopper-scope-row-sub">
              <label class="market-scope-check ${marketScanApplyAttrCeilings ? "on" : ""}" title="${ctx.escHtml(attrCeilingsTip)}">
                <input id="mktSafeAttrsCb" type="checkbox" ${marketScanApplyAttrCeilings ? "checked" : ""} />Safe Attrs
              </label>
              <label class="market-scope-check ${fairCompareOn ? "on" : ""}" title="Normalize listings with 20% quality, matching runes, and anoints for fair PoB2 comparison">
                <input id="mktFairCompareCb" type="checkbox" ${fairCompareOn ? "checked" : ""} />Fair Compare
              </label>
              <label class="market-scope-check shopper-instant-toggle ${marketScanInstantOnly ? "on" : ""}" title="Only show Instant Buyout listings (status: securable) — uncheck to include whisper / in-person trades">
                <input id="mktInstantOnlyCb" type="checkbox" ${marketScanInstantOnly ? "checked" : ""} />Instant Buy
              </label>
              <label class="market-scope-check ${marketScanExcludeCorrupted ? "on" : ""}" title="Exclude corrupted items so you can craft/exalt/socket them">
                <input id="mktNoCorruptCb" type="checkbox" ${marketScanExcludeCorrupted ? "checked" : ""} />No Corrupt
              </label>
              <details class="market-adv-details market-adv-inline">
                <summary>
                  <span>Advanced</span>
                  <span class="dim num" style="font-size:10px;">${ctx.escHtml(advFiltersSummary)} ▾</span>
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
                      <option value="gain" ${marketScanSort === "gain" ? "selected" : ""}>Best Gain / Fix</option>
                      <option value="value" ${marketScanSort === "value" ? "selected" : ""}>Best Value / Div</option>
                    </select>
                  </label>
                  <label class="market-scope-check ${marketScanRequireFit ? "on" : ""}" title="Require zero Str/Dex/Int, Spirit, or offhand-unequip shortfalls">
                    <input id="mktRequireFitCb" type="checkbox" ${marketScanRequireFit ? "checked" : ""} />Fit Build
                  </label>
                  <label class="market-scope-check ${!marketScanNonUnique ? "on" : ""}" title="Include Unique items in Trade 2 market scan">
                    <input id="mktIncludeUniquesCb" type="checkbox" ${!marketScanNonUnique ? "checked" : ""} />Include Uniques
                  </label>
                </div>
              </details>
              ${marketScanResult && marketScanResult.tradeUrl ? `<a href="${ctx.escHtml(marketScanResult.tradeUrl)}" target="_blank" rel="noopener" class="btn btn-sm btn-ghost" style="margin-left:auto;padding:2px 8px;font-size:10.5px;">Broad Search ↗</a>` : ""}
            </div>
          </div>
          ${mktScopeStale ? `<div class="subbox" style="padding:5px 10px;border-color:var(--border-brass);color:var(--gold-bright);font-size:11px;">Filters changed since last shop — press <b>Enter</b> or click <b>Shop Now</b> to refresh.</div>` : ""}
        `;

        const renderShopperCardHtml = (it, listKind, idx, mr) => {
          const cardKey = `${listKind}:${idx}`;
          shopperItemsByKey.set(cardKey, it);
          const isDirectRank = Boolean(mr.partyMode || mr.directShop || (it && it.verdict === "CUSTOM"));
          const rawStatus = String((it && it.status) || "").toUpperCase();
          const statusKind = !isDirectRank
            ? (rawStatus === "FIXES" || rawStatus === "PASS" || rawStatus === "BREAKS"
              ? rawStatus
              : ((String((it && it.verdict) || "").toUpperCase() === "BLOCKED" || it.fitOk === false) ? "BREAKS" : "PASS"))
            : "";
          const isShopBlocked = !isDirectRank && (statusKind === "BREAKS" || String((it && it.verdict) || "").toUpperCase() === "BLOCKED" || it.fitOk === false);
          const rarCls = it.rarity === "Unique" ? "rar-unique" : (it.rarity === "Magic" ? "rar-magic" : "");
          const statusBadgeHtml = statusKind === "FIXES"
            ? `<span class="shopper-status-pill is-fixes">${ctx.ico("shieldCheck")} FIXES</span>`
            : (statusKind === "BREAKS"
              ? `<span class="shopper-status-pill is-breaks">${ctx.ico("warn")} BREAKS</span>`
              : (statusKind === "PASS"
                ? `<span class="shopper-status-pill is-pass">${ctx.ico("check")} PASS</span>`
                : ""));
          const buyBadge = it.instantBuyout
            ? `<span class="pill pill-green pill-xs">Instant Buy</span>`
            : `<span class="pill pill-amber pill-xs">Whisper</span>`;
          const lvlBadge = isDirectRank
            ? (it.reqLevel ? `<span class="pill pill-xs num">Req Lv ${it.reqLevel}</span>` : "")
            : (it.levelsAway > 0
              ? `<span class="pill pill-amber pill-xs num">Req Lv ${it.reqLevel} (+${it.levelsAway} lvl${it.levelsAway === 1 ? "" : "s"})</span>`
              : (isShopBlocked
                ? (it.reqLevel ? `<span class="pill pill-xs num">Req Lv ${it.reqLevel}</span>` : "")
                : `<span class="pill pill-green pill-xs">Equip Now${it.reqLevel ? ` (Lv ${it.reqLevel})` : ""}</span>`));
          const reqAttrParts = [];
          if (Number(it.reqStr || 0) > 0) reqAttrParts.push(`S${it.reqStr}`);
          if (Number(it.reqDex || 0) > 0) reqAttrParts.push(`D${it.reqDex}`);
          if (Number(it.reqInt || 0) > 0) reqAttrParts.push(`I${it.reqInt}`);
          const reqAttrBadge = reqAttrParts.length
            ? `<span class="pill pill-xs num" title="Attribute requirements: Str ${it.reqStr || 0} / Dex ${it.reqDex || 0} / Int ${it.reqInt || 0}">Req ${reqAttrParts.join("/")}</span>`
            : "";

          const issuesFixed = Array.isArray(it.issuesFixed) ? it.issuesFixed.filter(Boolean) : [];
          const issuesBroken = Array.isArray(it.issuesBroken) ? it.issuesBroken.filter(Boolean) : [];
          const issuesDiffHtml = (issuesFixed.length || issuesBroken.length)
            ? `<div class="shopper-issues-diff">
                ${issuesFixed.map(f => `<span class="shopper-issue-chip is-fixed">${ctx.ico("check")} ${ctx.escHtml(f)}</span>`).join("")}
                ${issuesBroken.map(b => `<span class="shopper-issue-chip is-broken">${ctx.ico("warn")} ${ctx.escHtml(b)}</span>`).join("")}
              </div>`
            : "";

          const chips = [];
          if (!isDirectRank) {
            if (Math.abs(it.clearDpsPct || 0) >= 0.05) chips.push({ txt: `${ctx.fmtPobPct(it.clearDpsPct)} DPS`, good: it.clearDpsPct > 0 });
            if (it.bossDpsPct != null && Math.abs(it.bossDpsPct) >= 0.05 && Math.abs(it.bossDpsPct - (it.clearDpsPct || 0)) >= 0.25) {
              chips.push({ txt: `${ctx.fmtPobPct(it.bossDpsPct)} Boss`, good: it.bossDpsPct > 0 });
            }
            if (Math.abs(it.ehpPct || 0) >= 0.05) chips.push({ txt: `${ctx.fmtPobPct(it.ehpPct)} eHP`, good: it.ehpPct > 0 });
            if (Math.abs(it.worstMaxHitDelta || 0) >= 1) chips.push({ txt: `${ctx.fmtPobInt(it.worstMaxHitDelta)} Max Hit`, good: it.worstMaxHitDelta > 0 });
            if (it.lifeDelta) chips.push({ txt: `${ctx.fmtPobInt(it.lifeDelta)} Life`, good: it.lifeDelta > 0 });
            if (it.esDelta) chips.push({ txt: `${ctx.fmtPobInt(it.esDelta)} ES`, good: it.esDelta > 0 });
            if (it.spiritDelta) chips.push({ txt: `${ctx.fmtPobInt(it.spiritDelta)} Spirit`, good: it.spiritDelta > 0 });
            if (it.fireResDelta) chips.push({ txt: `${ctx.fmtPobInt(it.fireResDelta)}% Fire`, good: it.fireResDelta > 0 });
            if (it.coldResDelta) chips.push({ txt: `${ctx.fmtPobInt(it.coldResDelta)}% Cold`, good: it.coldResDelta > 0 });
            if (it.lightResDelta) chips.push({ txt: `${ctx.fmtPobInt(it.lightResDelta)}% Light`, good: it.lightResDelta > 0 });
            if (it.chaosResDelta) chips.push({ txt: `${ctx.fmtPobInt(it.chaosResDelta)}% Chaos`, good: it.chaosResDelta > 0 });
            const attrBits = [];
            if (it.strDelta) attrBits.push(`${it.strDelta > 0 ? "+" : ""}${it.strDelta} Str`);
            if (it.dexDelta) attrBits.push(`${it.dexDelta > 0 ? "+" : ""}${it.dexDelta} Dex`);
            if (it.intDelta) attrBits.push(`${it.intDelta > 0 ? "+" : ""}${it.intDelta} Int`);
            if (attrBits.length) {
              const attrNet = (it.strDelta || 0) + (it.dexDelta || 0) + (it.intDelta || 0);
              chips.push({ txt: attrBits.join(" "), good: attrNet >= 0 });
            }
            if (Math.abs(it.moveSpeedDeltaPct || 0) >= 0.5) {
              chips.push({ txt: `${ctx.fmtPobInt(Math.round(it.moveSpeedDeltaPct))}% MS`, good: it.moveSpeedDeltaPct > 0 });
            }
            if (Math.abs(it.manaSustainNetDelta || 0) >= 1) {
              const msVal = Number(it.manaSustainNetDelta);
              chips.push({ txt: `${msVal > 0 ? "+" : ""}${Math.round(msVal)}/s Mana`, good: msVal > 0 });
            }
            if (Math.abs(it.lifeRegenNetDelta || 0) >= 1) {
              const lrVal = Number(it.lifeRegenNetDelta);
              chips.push({ txt: `${lrVal > 0 ? "+" : ""}${Math.round(lrVal)}/s Regen`, good: lrVal > 0 });
            }
          } else if (Array.isArray(it.matchedWantedLabels) && it.matchedWantedLabels.length) {
            it.matchedWantedLabels.forEach(lbl => chips.push({ txt: lbl, good: true }));
          }
          const nonLvlWarns = (it.warnings || []).filter(w => !/^Requires Level /i.test(w));

          const valuePillHtml = !isDirectRank
            ? (it.dpsPerDiv != null && Number.isFinite(Number(it.dpsPerDiv)) && Math.abs(Number(it.dpsPerDiv)) >= 0.05
              ? `<span class="shopper-value-pill num" title="PoB2 Clear DPS % gained per Divine Orb">${Number(it.dpsPerDiv) >= 0 ? "+" : ""}${Number(it.dpsPerDiv).toFixed(1)}% DPS/Div</span>`
              : (it.fixScore != null && Number(it.fixScore) > 0
                ? `<span class="shopper-value-pill num" title="PoB2 Build-Fix Score">Fix Score ${Math.round(Number(it.fixScore))}</span>`
                : (it.gainPerExalt != null && Number.isFinite(Number(it.gainPerExalt))
                  ? `<span class="shopper-value-pill num">${Number(it.gainPerExalt) >= 0 ? "+" : ""}${Number(it.gainPerExalt).toFixed(2)}%/ex</span>`
                  : "")))
            : "";

          const isCompositeScoreGoal = ["auto_fix", "cap_resists", "fix_spirit", "fix_sustain"].includes(normalizeUiShopperGoal(mr.goal || marketScanGoal));
          const heroScoreNum = Number(it.modeGainPct || 0);
          const heroPrimaryTxt = isCompositeScoreGoal
            ? `${heroScoreNum >= 0 ? "+" : ""}${heroScoreNum.toFixed(1)} Score`
            : ctx.fmtPobPct(heroScoreNum);
          const heroHtml = isDirectRank
            ? `<div class="market-gain-hero">
                <span class="market-gain-pct">${ctx.escHtml(it.priceDisplay || "—")}</span>
                <span class="dim" style="font-size:9.5px;">${it.totalWantedCount > 0 ? `${it.matchedWantedCount}/${it.totalWantedCount} Mods` : "Matched"}</span>
              </div>`
            : `<div class="market-gain-hero" title="${isCompositeScoreGoal ? "Composite PoB2 goal score (DPS + eHP + diagnosed issue fix bonus)" : "PoB2 mode gain %"}">
                ${statusBadgeHtml}
                <span class="market-gain-pct" style="${heroScoreNum < 0 ? "color:var(--amber);" : ""}">${heroPrimaryTxt}</span>
                ${valuePillHtml}
              </div>`;
          const mktArtUrl = ctx.resolveRealItemArtUrl(it.itemName, it.baseName || it.baseType || "", it.iconUrl || it.icon || "");
          const directUrl = (it.directTradeUrl && /^https:\/\//i.test(String(it.directTradeUrl).trim())) ? String(it.directTradeUrl).trim() : "";
          const broadUrl = (mr.tradeUrl && /^https:\/\//i.test(String(mr.tradeUrl).trim())) ? String(mr.tradeUrl).trim() : "";
          const primaryTradeHref = directUrl || broadUrl;
          const showBroadSecondary = Boolean(broadUrl && directUrl && broadUrl !== directUrl);
          const cardStateCls = statusKind === "FIXES"
            ? "is-fixes"
            : (statusKind === "BREAKS" ? "is-breaks" : (listKind === "main" && idx === 0 && !isShopBlocked ? "top-pick" : ""));
          const itemSlotForCart = CS.normalizeCartSlotKey(it.slotName || mr.slot || marketScanSlot || "");
          const inCartNow = Boolean(it.itemRaw && itemSlotForCart && isItemInVirtualCart(itemSlotForCart, it.itemRaw));
          const unlockSteps = (!isDirectRank && Array.isArray(it.unlockSteps)) ? it.unlockSteps : [];
          const unlockBarHtml = unlockSteps.length
            ? `<div class="shopper-unlock-bar">
                <div class="shopper-unlock-txt">
                  <span>${ctx.ico("unlock")}</span>
                  <span><b>2-Step Unlock:</b> ${ctx.escHtml(unlockSteps[0].summary || `Shop ${unlockSteps[0].enablerSlot} (${unlockSteps[0].label})`)}</span>
                </div>
                <div class="shopper-unlock-btns">
                  <button type="button" class="btn btn-sm btn-brass shopper-unlock-btn" data-shopper-unlock-key="${cardKey}" data-unlock-step-idx="0" title="Pin this item to Virtual Swap Cart and shop ${ctx.escHtml(unlockSteps[0].enablerSlot)} to cover ${ctx.escHtml(unlockSteps[0].label)}">Pin &amp; Shop ${ctx.escHtml(unlockSteps[0].enablerSlot)} (${ctx.escHtml(unlockSteps[0].label)}) →</button>
                </div>
              </div>`
            : "";

          return `<div class="market-item-card ${cardStateCls}">
            ${it.shopperVerdict ? `<div class="shopper-verdict-line">${ctx.escHtml(it.shopperVerdict)}</div>` : ""}
            <div class="market-item-top">
              ${ctx.renderArtThumbFrame(mktArtUrl, "is-md")}
              <div style="min-width:0;flex:1;">
                <div class="market-item-name ${rarCls}">${listKind === "unlockable" ? "2-Step " : ""}#${idx + 1} ${ctx.escHtml(it.itemName)}</div>
                <div class="market-meta-row" style="margin-top:3px;">
                  ${buyBadge}
                  <span class="pill pill-brass pill-xs num">${ctx.escHtml(it.priceDisplay || "—")}</span>
                  ${lvlBadge}
                  ${reqAttrBadge}
                  ${Number(it.quality || 0) > 0 ? `<span class="pill pill-xs num">Q${it.quality}%</span>` : ""}
                  ${it.corrupted ? `<span class="pill pill-red pill-xs">Corrupted</span>` : ""}
                  ${it.mirrored ? `<span class="pill pill-blue pill-xs">Mirrored</span>` : ""}
                  ${it.sanctified ? `<span class="pill pill-amber pill-xs">Sanctified</span>` : ""}
                  ${it.ageLabel ? `<span class="dim">${ctx.escHtml(it.ageLabel)}</span>` : ""}
                  ${it.ilvl ? `<span class="dim num">iLvl ${it.ilvl}</span>` : ""}
                </div>
              </div>
              ${heroHtml}
            </div>
            ${issuesDiffHtml}
            ${chips.length ? `<div class="advisor-weights">${chips.slice(0, 12).map(c => `<span class="adv-chip ${c.good ? "chip-good" : "chip-bad"}">${ctx.escHtml(c.txt)}</span>`).join("")}</div>` : ""}
            ${Array.isArray(it.fairSocketsAdded) && it.fairSocketsAdded.length ? `<div class="dim" style="font-size:10.5px;color:var(--sage-bright);">Fair Compare: ${ctx.escHtml(it.fairSocketsAdded.join(", "))}</div>` : ""}
            ${nonLvlWarns.length ? `<div class="pob-warn-box" style="padding:4px 7px;font-size:10.5px;">${ctx.ico("warn")} ${nonLvlWarns.map(w => ctx.escHtml(w)).join(" · ")}</div>` : ""}
            ${unlockBarHtml}
            ${Array.isArray(it.keyMods) && it.keyMods.length ? `<div class="market-mods-list">${it.keyMods.slice(0, 6).map(m => `<div>${ctx.escHtml(m)}</div>`).join("")}</div>` : ""}
            <div class="shopper-card-actions">
              ${primaryTradeHref ? `<a href="${ctx.escHtml(primaryTradeHref)}" target="_blank" rel="noopener" class="btn btn-sm btn-brass" title="${directUrl ? `Open exact Trade 2 listing${it.seller ? ` (${it.seller})` : ""}` : "Open Trade 2 search"}">${directUrl ? "Direct Listing" : "Trade 2"}${it.seller && !directUrl ? ` (${ctx.escHtml(it.seller)})` : ""} ↗</a>` : ""}
              ${showBroadSecondary ? `<a href="${ctx.escHtml(broadUrl)}" target="_blank" rel="noopener" class="btn btn-sm btn-ghost" title="Open full Trade 2 search query">Broad Search ↗</a>` : ""}
              ${it.itemRaw && itemSlotForCart ? `<button type="button" class="btn btn-sm btn-ghost shopper-cart-btn ${inCartNow ? "is-in-cart" : ""}" data-shopper-cart-key="${cardKey}" title="${inCartNow ? "Remove from Virtual Swap Cart" : `Pin to Virtual Swap Cart (${itemSlotForCart}) to simulate multi-slot swaps together`}">${ctx.ico("cart")} ${inCartNow ? "In Cart" : "+ Cart"}</button>` : ""}
              ${!it.instantBuyout && it.whisper ? `<button type="button" class="btn btn-sm btn-ghost shopper-whisper-btn" data-shopper-whisper-key="${cardKey}">Copy Whisper</button>` : ""}
              ${it.itemRaw ? `<button type="button" class="btn btn-sm btn-ghost shopper-craft-btn" data-shopper-craft-key="${cardKey}">Craft Lab</button>` : ""}
              ${it.itemRaw ? `<button type="button" class="btn btn-sm btn-ghost shopper-copy-btn" data-shopper-copy-key="${cardKey}">Copy Item</button>` : ""}
            </div>
          </div>`;
        };

        let mktContent = "";
        if (marketScanLoading) {
          const shopDesc = (marketScanPrompt || "").trim()
            ? `"${ctx.escHtml(marketScanPrompt.trim())}"`
            : `<b>${ctx.escHtml(marketScanSlot)}</b> (${ctx.escHtml(goalLabelMap[marketScanGoal] || marketScanGoal)})`;
          mktContent = `<div class="subbox muted" style="text-align:center;padding:18px;">Shopping public PoE 2 Trade 2 (${marketScanInstantOnly ? "Instant Buyout Only" : "Instant + Whisper"}) for ${shopDesc} and proving candidates locally in PoB2…</div>`;
        } else if (marketScanResult) {
          const mr = marketScanResult;
          const items = Array.isArray(mr.results) ? mr.results : [];
          const unlockableItems = Array.isArray(mr.unlockableResults) ? mr.unlockableResults : [];
          const pills = (Array.isArray(mr.filterPills) ? mr.filterPills : []).filter(p => {
            const s = String(p || "").trim();
            if (!s) return false;
            // Hide pills that simply echo the visible Slot / Level / Budget / Instant Buy controls above
            if (/^(Instant Buyout Only|Any Level|<= Lv \d+|<= \d+(?:\.\d+)?\s*(?:Ex|Div|c))$/i.test(s)) return false;
            if (mr.slot && s.toLowerCase() === String(mr.slot).toLowerCase()) return false;
            return true;
          });
          const pillsHtml = pills.length
            ? `<div class="shopper-parsed-pills">${pills.map(p => `<span class="shopper-pill">${ctx.escHtml(p)}</span>`).join("")}</div>`
            : "";
          const isDirectShopResp = Boolean(mr.partyMode || mr.directShop);
          const partyBannerHtml = mr.partyMode
            ? `<div class="shopper-info-banner party">${ctx.ico("spark")} <b>Ally / Custom Shop:</b> ${ctx.escHtml(mr.partyReason || "Ranked by requested PoE 2 1.0 mods and Instant Buyout price.")}</div>`
            : (mr.directShop
              ? `<div class="shopper-info-banner party">${ctx.ico("spark")} <b>Direct Trade 2 Shop:</b> ${ctx.escHtml(mr.partyReason || "Ranked directly by requested PoE 2 1.0 mods and Instant Buyout price.")}</div>`
              : "");
          const relaxBannerHtml = mr.relaxedNote
            ? `<div class="shopper-info-banner relax">${ctx.ico("info")} ${ctx.escHtml(mr.relaxedNote)}</div>`
            : "";
          const activeGoalLbl = goalLabelMap[normalizeUiShopperGoal(mr.goal || marketScanGoal)] || (mr.mode || advMode);
          const summaryLine = mr.ok
            ? `<div class="dim" style="font-size:11px;margin-bottom:6px;display:flex;justify-content:space-between;align-items:center;gap:8px;flex-wrap:wrap;">
                <span><b>${ctx.escHtml(mr.slot || marketScanSlot)}</b>${mr.partyMode ? " (Ally / Custom)" : (mr.directShop ? " (Direct Shop)" : ` (${ctx.escHtml(activeGoalLbl)})`)} · Found <b>${Number(mr.totalMatches || 0).toLocaleString()}</b> in <b>${ctx.escHtml(mr.league || "")}</b> · Simulated <b>${mr.evaluatedCount || 0}</b>${!isDirectShopResp ? ` in <b>${mr.calcMs || 0}ms</b>` : ""}${mr.cached ? " (cache)" : ""} · <b>${items.length}</b> shown${unlockableItems.length ? ` · <b>${unlockableItems.length}</b> 2-step unlockable` : ""}</span>
                <span style="font-size:10px;opacity:0.75;">ToS-safe public Trade 2 · PoB2 simulated locally</span>
              </div>`
            : "";
          const unlockableSecHtml = unlockableItems.length
            ? `<div class="shopper-unlockable-sec">
                <div class="shopper-unlockable-hdr">
                  <div style="display:flex;align-items:center;gap:6px;flex-wrap:wrap;">
                    <span style="color:var(--gold-bright);display:inline-flex;align-items:center;">${ctx.ico("unlock")}</span>
                    <b style="color:var(--gold-bright);font-size:12px;">Unlockable Upgrades (2-Step · ${unlockableItems.length})</b>
                    <span class="dim" style="font-size:10.5px;">High-upside items needing 1 secondary slot swap — click <b>Pin &amp; Shop</b> to solve both together</span>
                  </div>
                </div>
                <div class="market-results-grid">
                  ${unlockableItems.map((it, idx) => renderShopperCardHtml(it, "unlockable", idx, mr)).join("")}
                </div>
              </div>`
            : "";
          if (mr.rateLimited) {
            mktContent = `${pillsHtml}<div class="pob-warn-box">${ctx.ico("clock")} GGG Trade 2 rate-limit cooldown (${mr.retryAfterSec || 5}s) — click <b>Broad Search ↗</b> or retry shortly.</div>`;
          } else if (!mr.ok) {
            mktContent = `${pillsHtml}${errBannerHtml}`;
          } else if (!items.length && !unlockableItems.length) {
            mktContent = `${errBannerHtml}${pillsHtml}${partyBannerHtml}${relaxBannerHtml}${summaryLine}<div class="subbox muted" style="text-align:center;padding:16px;">
              No listings in the top ${mr.fetchedCount || 0} Trade 2 matches met your ${mr.instantBuyoutOnly ? "<b>Instant Buyout</b> / " : ""}level / budget${isDirectShopResp ? "" : " / fit"} criteria for <b>${ctx.escHtml(mr.slot || marketScanSlot)}</b>.<br/>
              Try raising <b>Budget</b>, loosening one mod roll, toggling off <b>Instant Buy</b>, or opening the broad search on Trade 2.
            </div>`;
          } else if (!items.length && unlockableItems.length) {
            mktContent = `${errBannerHtml}${pillsHtml}${partyBannerHtml}${relaxBannerHtml}${summaryLine}
              <div class="subbox muted" style="text-align:center;padding:11px;font-size:11.5px;">
                0 standalone drop-in listings fit without breaking a secondary stat — <b>${unlockableItems.length}</b> high-upside <b>2-Step Unlock</b> upgrade${unlockableItems.length === 1 ? "" : "s"} surfaced below!
              </div>
              ${unlockableSecHtml}`;
          } else {
            mktContent = `${errBannerHtml}${pillsHtml}${partyBannerHtml}${relaxBannerHtml}${summaryLine}
              <div class="market-results-grid">
                ${items.map((it, idx) => renderShopperCardHtml(it, "main", idx, mr)).join("")}
              </div>
              ${unlockableSecHtml}
            `;
          }
        } else {
          mktContent = `${errBannerHtml}<div class="subbox muted" style="text-align:center;padding:18px;line-height:1.55;">
            Click <b style="color:var(--gold-bright);">Fix</b> on any detected Build Diagnosis issue above, pick a <b style="color:var(--gold-bright);">Goal</b>, or ask Omen in plain English.<br/>
            Defaults to <b>Safe Attrs</b>, <b>Fair Compare</b>, <b>Instant Buy</b>, and <b>Equippable Now (≤ Lv ${charLvl})</b> — proven locally in Path of Building 2!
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
            const px = ctx.formatExDivPrice(r.costEx, r.costDiv);
            return matchesAdvisorBudget(px.costEx);
          });
          runesHtml = filteredRunes.length ? `
            <div class="advisor-list">
              ${filteredRunes.slice(0, 10).map((r, i) => {
                const chips = [];
                if (Math.abs(r.clearDpsPct || 0) >= 0.05) chips.push({ txt: `${ctx.fmtPobPct(r.clearDpsPct)} Clear DPS`, good: r.clearDpsPct > 0 });
                if (r.bossDpsPct != null && Math.abs(r.bossDpsPct) >= 0.05) chips.push({ txt: `${ctx.fmtPobPct(r.bossDpsPct)} Boss DPS`, good: r.bossDpsPct > 0 });
                if (Math.abs(r.ehpPct || 0) >= 0.05) chips.push({ txt: `${ctx.fmtPobPct(r.ehpPct)} eHP`, good: r.ehpPct > 0 });
                if (Math.abs(r.worstMaxHitDelta || 0) >= 1) chips.push({ txt: `${ctx.fmtPobInt(r.worstMaxHitDelta)} Max Hit`, good: r.worstMaxHitDelta > 0 });
                const sockBadge = r.needsArtificerOrb
                  ? `<span class="pill pill-amber pill-xs">Needs Artificer's Orb</span>`
                  : (r.isEmptySocket ? `<span class="pill pill-green pill-xs">Empty Socket</span>` : "");
                const px = ctx.formatExDivPrice(r.costEx, r.costDiv);
                const gpe = r.gainPerExalt != null && Number.isFinite(Number(r.gainPerExalt))
                  ? Number(r.gainPerExalt)
                  : (px.costEx && px.costEx > 0 ? Number(r.compositeScore || 0) / px.costEx : null);
                const runeArtUrl = ctx.resolveRealItemArtUrl(r.runeName, "", r.iconUrl || "");
                return `<div class="advisor-row">
                  <div class="adv-row-main">
                    <div class="adv-row-head">
                      <span class="num muted" style="width:20px;">#${i + 1}</span>
                      ${ctx.renderArtThumbFrame(runeArtUrl, "is-sm")}
                      <b style="color:var(--gold-bright);">${ctx.escHtml(r.runeName)}</b>
                      <span class="pill pill-xs">${ctx.escHtml(r.augmentType || "Rune")}</span>
                      ${sockBadge}
                      ${px.short ? `<span class="pill pill-brass pill-xs num" title="${ctx.escHtml(px.full)}">${ctx.escHtml(px.short)}</span>` : ""}
                      ${gpe != null ? `<span class="dim num" style="font-size:10.5px;" title="Composite score gain per Exalted Orb">+${gpe.toFixed(2)} Score/Ex</span>` : ""}
                      <span class="dim" style="font-size:11.5px;">→ <b>${ctx.escHtml(r.slotName)}</b> (${ctx.escHtml(r.equippedName)}${r.replacesRune ? `, replacing ${ctx.escHtml(r.replacesRune)}` : ""})</span>
                    </div>
                    ${r.modSummary ? `<div class="adv-row-sub">${ctx.escHtml(r.modSummary)}</div>` : ""}
                    ${r.manaWarning ? `<div class="mana-warn-badge mt-8">${ctx.ico("warn")} ${ctx.escHtml(r.manaWarning)}</div>` : ""}
                    <div class="advisor-weights" style="margin-top:4px;">${chips.map(c => `<span class="adv-chip ${c.good ? "chip-good" : "chip-bad"}">${ctx.escHtml(c.txt)}</span>`).join("")}</div>
                  </div>
                  <div class="adv-row-btns" style="align-items:center;">
                    <span class="pill pill-green pill-xs num">+${Number(r.compositeScore || 0).toFixed(1)}</span>
                    ${r.tradeUrl ? `<a href="${ctx.escHtml(r.tradeUrl)}" target="_blank" rel="noopener" class="btn btn-sm btn-brass">Trade 2 ↗</a>` : ""}
                  </div>
                </div>`;
              }).join("")}
            </div>
          ` : `<div class="subbox muted" style="text-align:center;">No Runes / Soul Cores within your current Max Budget filter — switch budget to <b>All</b> to see all recommendations.</div>`;
        } else {
          runesHtml = `<div class="subbox muted" style="text-align:center;">Equip gear with sockets (or scan with F6 + Ctrl+C) to see PoB2 Rune &amp; Soul Core swaps.</div>`;
        }

        const eqAmuletForAdv = ctx.getEffectiveGearSlot("Amulet");
        const anointAmuletArtUrl = ctx.resolveRealItemArtUrl(
          (eqAmuletForAdv && (eqAmuletForAdv.name || eqAmuletForAdv.displayName)) || "",
          (eqAmuletForAdv && eqAmuletForAdv.base) || "Stellar Amulet",
          (eqAmuletForAdv && (eqAmuletForAdv.iconUrl || (eqAmuletForAdv.price && eqAmuletForAdv.price.iconUrl))) || ""
        );
        let anointsHtml = "";
        if (pobAnointAdvisorLoadingKey && !pobAnointAdvisor) {
          anointsHtml = `<div class="subbox muted" style="text-align:center;">Ranking ~960 PoE 2 Liquid Emotion Amulet Anoints in Path of Building 2…</div>`;
        } else if (pobAnointAdvisor && Array.isArray(pobAnointAdvisor.recommendations) && pobAnointAdvisor.recommendations.length) {
          const filteredAnoints = pobAnointAdvisor.recommendations.filter(a => {
            const px = ctx.formatExDivPrice(a.costEx, a.costDiv);
            return matchesAdvisorBudget(px.costEx);
          });
          anointsHtml = filteredAnoints.length ? `
            <div class="anoint-adv-grid">
              ${filteredAnoints.slice(0, 9).map((a, i) => {
                const chips = [];
                if (Math.abs(a.clearDpsPct || 0) >= 0.05) chips.push({ txt: `${ctx.fmtPobPct(a.clearDpsPct)} Clear DPS`, good: a.clearDpsPct > 0 });
                if (a.bossDpsPct != null && Math.abs(a.bossDpsPct) >= 0.05) chips.push({ txt: `${ctx.fmtPobPct(a.bossDpsPct)} Boss DPS`, good: a.bossDpsPct > 0 });
                if (Math.abs(a.ehpPct || 0) >= 0.05) chips.push({ txt: `${ctx.fmtPobPct(a.ehpPct)} eHP`, good: a.ehpPct > 0 });
                if (Math.abs(a.worstMaxHitDelta || 0) >= 1) chips.push({ txt: `${ctx.fmtPobInt(a.worstMaxHitDelta)} Max Hit`, good: a.worstMaxHitDelta > 0 });
                const emotionChips = (a.recipe || []).map(ctx.renderEmotionChipHtml).join("");
                const manaWarn = ctx.isAnointManaWarning(a);
                const px = ctx.formatExDivPrice(a.costEx, a.costDiv);
                const gpe = a.gainPerExalt != null && Number.isFinite(Number(a.gainPerExalt))
                  ? Number(a.gainPerExalt)
                  : (px.costEx && px.costEx > 0 ? Number(a.compositeScore || 0) / px.costEx : null);
                return `<div class="anoint-adv-card" ${manaWarn ? 'style="border-color:var(--border-brass);"' : ""}>
                  <div class="advisor-slot-top">
                    <span style="display:inline-flex;align-items:center;gap:7px;min-width:0;">${ctx.renderArtThumbFrame(anointAmuletArtUrl, "is-sm")}<span class="advisor-rank">#${i + 1} ${ctx.escHtml(a.name)}</span></span>
                    <div style="display:flex;gap:4px;align-items:center;">
                      ${a.tradeUrl ? `<a href="${ctx.escHtml(a.tradeUrl)}" target="_blank" rel="noopener" class="btn btn-sm btn-brass" style="padding:2px 7px;font-size:10.5px;">Trade 2 ↗</a>` : ""}
                      <button type="button" class="btn btn-sm btn-ghost locate-anoint-btn" data-anoint-id="${ctx.escHtml(String(a.nodeId || ""))}" data-anoint-name="${ctx.escHtml(a.name)}" title="Jump to notable on Passive Tree">Tree ↗</button>
                    </div>
                  </div>
                  <div style="display:flex;align-items:center;justify-content:space-between;gap:6px;flex-wrap:wrap;">
                    <div class="omen-emotion-chips" style="display:flex;flex-wrap:wrap;gap:4px;">${emotionChips}</div>
                    ${(px.short || gpe != null) ? `<div style="display:flex;gap:5px;align-items:center;" class="num">
                      ${px.short ? `<span class="pill pill-brass pill-xs" title="${ctx.escHtml(px.full)}">${ctx.escHtml(px.short)}</span>` : ""}
                      ${gpe != null ? `<span class="dim" style="font-size:10px;" title="Composite score gain per Exalted Orb">+${gpe.toFixed(2)} Score/Ex</span>` : ""}
                    </div>` : ""}
                  </div>
                  ${manaWarn ? `<div class="mana-warn-badge" title="${ctx.escHtml(manaWarn)}">${ctx.ico("warn")} ${ctx.escHtml(manaWarn)}</div>` : ""}
                  <div class="advisor-weights">${chips.map(c => `<span class="adv-chip ${c.good ? "chip-good" : "chip-bad"}">${ctx.escHtml(c.txt)}</span>`).join("")}</div>
                  ${a.stats && a.stats.length ? `<div class="dim" style="font-size:10.5px;line-height:1.35;">${a.stats.slice(0, 3).map(s => ctx.escHtml(s)).join("<br>")}</div>` : ""}
                </div>`;
              }).join("")}
            </div>
          ` : `<div class="subbox muted" style="text-align:center;">No Amulet Anoints within your current Max Budget filter — switch budget to <b>All</b> to see all recommendations.</div>`;
        } else {
          anointsHtml = `<div class="subbox muted" style="text-align:center;">Click <b>Refresh</b> to rank PoE 2 Amulet Anoints for your live character.</div>`;
        }

        const isAmuletLocked = Boolean(pobAnointAdvisor && pobAnointAdvisor.amuletLocked);
        const amuletLockReason = String((pobAnointAdvisor && pobAnointAdvisor.amuletLockReason) || "").trim()
          || "Equipped Amulet cannot be instilled (Corrupted / Sanctified / Mirrored) — rankings shown for your next uncorrupted Amulet.";
        const amuletLockNoticeHtml = isAmuletLocked
          ? `<div class="pob-caution-box" style="margin:0 0 8px 0;">${ctx.ico("warn")} <span>${ctx.escHtml(amuletLockReason)}</span></div>`
          : "";

        let targetAnointBannerHtml = "";
        const advTargetIntel = ctx.getActiveTargetIntel();
        const guidePack = ctx.activeGuidePack;
        if (advTargetIntel.targetAnoint) {
          const taName = advTargetIntel.targetAnoint;
          const taNodeInfo = ctx.lookupAnointNodeByName(taName);
          const packOils = (guidePack && guidePack.tree && guidePack.tree.bisAnoint && guidePack.tree.bisAnoint.name && guidePack.tree.bisAnoint.name.toLowerCase() === taName.toLowerCase() && Array.isArray(guidePack.tree.bisAnoint.oils))
            ? guidePack.tree.bisAnoint.oils : [];
          const taOils = (taNodeInfo && taNodeInfo.recipe.length) ? taNodeInfo.recipe : packOils;
          const eqAnointNow = ctx.getEquippedAmuletAnoint();
          const taMatched = Boolean(eqAnointNow && eqAnointNow.toLowerCase() === taName.toLowerCase());
          const taAdvHit = (pobAnointAdvisor && Array.isArray(pobAnointAdvisor.recommendations))
            ? pobAnointAdvisor.recommendations.find(a => a && String(a.name || "").toLowerCase() === taName.toLowerCase())
            : null;
          const taChips = [];
          if (taAdvHit && Math.abs(taAdvHit.clearDpsPct || 0) >= 0.05) taChips.push({ txt: `${ctx.fmtPobPct(taAdvHit.clearDpsPct)} Clear DPS`, good: taAdvHit.clearDpsPct > 0 });
          if (taAdvHit && taAdvHit.bossDpsPct != null && Math.abs(taAdvHit.bossDpsPct) >= 0.05) taChips.push({ txt: `${ctx.fmtPobPct(taAdvHit.bossDpsPct)} Boss DPS`, good: taAdvHit.bossDpsPct > 0 });
          if (taAdvHit && Math.abs(taAdvHit.ehpPct || 0) >= 0.05) taChips.push({ txt: `${ctx.fmtPobPct(taAdvHit.ehpPct)} eHP`, good: taAdvHit.ehpPct > 0 });
          const taOilsHtml = taOils.slice(0, 3).map(ctx.renderEmotionChipHtml).join("");
          const taStats = (taNodeInfo && taNodeInfo.stats.length) ? taNodeInfo.stats : ((taAdvHit && Array.isArray(taAdvHit.stats)) ? taAdvHit.stats : []);
          targetAnointBannerHtml = `
            <div class="target-anoint-banner">
              <div class="target-anoint-banner-top">
                <div style="display:flex;align-items:center;gap:7px;flex-wrap:wrap;">
                  ${ctx.renderArtThumbFrame(anointAmuletArtUrl, "is-sm")}
                  <span class="pill pill-pink pill-xs">Target Anoint</span>
                  <b style="color:var(--gold-bright);font-size:13px;">${ctx.escHtml(taName)}</b>
                  <span class="pill ${taMatched ? "pill-green" : "pill-amber"} pill-xs">${taMatched ? `${ctx.ico("check")} Equipped on Amulet` : "Need Anoint"}</span>
                  ${!taMatched && isAmuletLocked ? `<span class="pill pill-red pill-xs" title="${ctx.escHtml(amuletLockReason)}">Amulet Locked</span>` : ""}
                  ${advTargetIntel.sourceLabel ? `<span class="dim" style="font-size:11px;">(${ctx.escHtml(advTargetIntel.sourceLabel)})</span>` : ""}
                </div>
                <button type="button" class="btn btn-sm btn-ghost locate-anoint-btn" data-anoint-id="${ctx.escHtml(taNodeInfo ? taNodeInfo.key : "")}" data-anoint-name="${ctx.escHtml(taName)}" title="Jump to target anoint notable on Passive Tree">Tree ↗</button>
              </div>
              ${taOilsHtml ? `<div class="omen-emotion-chips" style="display:flex;flex-wrap:wrap;gap:5px;">${taOilsHtml}</div>` : `<div class="dim" style="font-size:11px;">Distilled Emotion recipe resolves automatically once Passive Tree atlas is loaded.</div>`}
              ${taChips.length ? `<div class="advisor-weights">${taChips.map(c => `<span class="adv-chip ${c.good ? "chip-good" : "chip-bad"}">${ctx.escHtml(c.txt)}</span>`).join("")}</div>` : ""}
              ${taStats.length ? `<div class="dim" style="font-size:11px;line-height:1.35;">${taStats.slice(0, 3).map(s => ctx.escHtml(s)).join(" · ")}</div>` : ""}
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
                <div style="display:flex;align-items:center;gap:6px;flex-wrap:wrap;">
                  <span class="section-kicker" style="font-size:12px;">Amulet Anoints (Liquid Emotions)</span>
                  ${isAmuletLocked ? `<span class="pill pill-red pill-xs" title="${ctx.escHtml(amuletLockReason)}">Amulet Locked</span>` : ""}
                </div>
                <span class="dim" style="font-size:11px;">${advTargetIntel.targetAnoint
                  ? `Target Anoint: ${ctx.escHtml(advTargetIntel.targetAnoint)}${pobAnointAdvisor ? ` · ${pobAnointAdvisor.evaluatedCount} notables ranked in ${pobAnointAdvisor.calcMs}ms` : ""}`
                  : ((guidePack && guidePack.tree && guidePack.tree.bisAnoint && guidePack.tree.bisAnoint.name)
                    ? `Guide BIS: ${ctx.escHtml(guidePack.tree.bisAnoint.name)}${(guidePack.tree.budgetAnoint && guidePack.tree.budgetAnoint.name) ? ` (Budget: ${ctx.escHtml(guidePack.tree.budgetAnoint.name)})` : ""}`
                    : (ctx.isArcMercBuild() ? "ARC v2.2 BIS: Grace of the Ancestors (Budget: All Natural)" : (pobAnointAdvisor ? `${pobAnointAdvisor.evaluatedCount} notables ranked in ${pobAnointAdvisor.calcMs}ms` : "")))}</span>
              </div>
              ${amuletLockNoticeHtml}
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
          bodyHtml = `<div class="subbox muted" style="text-align:center;">${ctx.escHtml(pobUniqueAdvisorError)}</div>`;
        } else if (pobUniqueAdvisor && pobUniqueAdvisor.recommendations && pobUniqueAdvisor.recommendations.length) {
          const filteredUniques = pobUniqueAdvisor.recommendations.filter(u => {
            const px = ctx.formatExDivPrice(u.costEx ?? u.priceExalted, u.costDiv ?? u.priceDivine, u.priceDisplay);
            return matchesAdvisorBudget(px.costEx);
          });
          bodyHtml = `${errBannerHtml}${uniqBudgetBar}
            <div class="dim" style="font-size:11px;margin-bottom:6px;">Evaluated <b>${pobUniqueAdvisor.evaluatedCount}</b> PoE 2 uniques in <b>${pobUniqueAdvisor.calcMs}ms</b> · <b>${filteredUniques.length}</b> shown (${pobUniqueAdvisor.upgradeCount} upgrades)</div>
            ${filteredUniques.length ? `<div class="advisor-unique-grid">
              ${filteredUniques.slice(0, 12).map(u => {
                const deltas = [];
                if (Math.abs(u.clearDpsPct || 0) >= 0.1) deltas.push({ txt: `${ctx.fmtPobPct(u.clearDpsPct)} Clear DPS`, good: u.clearDpsPct > 0 });
                if (u.bossDpsPct != null && Math.abs(u.bossDpsPct) >= 0.1) deltas.push({ txt: `${ctx.fmtPobPct(u.bossDpsPct)} Boss DPS`, good: u.bossDpsPct > 0 });
                if (Math.abs(u.ehpPct || 0) >= 0.1) deltas.push({ txt: `${ctx.fmtPobPct(u.ehpPct)} eHP`, good: u.ehpPct > 0 });
                if (Math.abs(u.worstMaxHitPct || 0) >= 0.5) deltas.push({ txt: `${ctx.fmtPobPct(u.worstMaxHitPct)} Max Hit`, good: u.worstMaxHitPct > 0 });
                if (u.coldResDelta) deltas.push({ txt: `${ctx.fmtPobInt(u.coldResDelta)}% Cold`, good: u.coldResDelta > 0 });
                if (u.fireResDelta) deltas.push({ txt: `${ctx.fmtPobInt(u.fireResDelta)}% Fire`, good: u.fireResDelta > 0 });
                if (u.lightResDelta) deltas.push({ txt: `${ctx.fmtPobInt(u.lightResDelta)}% Light`, good: u.lightResDelta > 0 });
                if (u.lifeDelta) deltas.push({ txt: `${ctx.fmtPobInt(u.lifeDelta)} Life`, good: u.lifeDelta > 0 });
                if (Math.abs(u.moveSpeedDeltaPct || 0) >= 1) deltas.push({ txt: `${ctx.fmtPobInt(u.moveSpeedDeltaPct)}% MS`, good: u.moveSpeedDeltaPct > 0 });
                const px = ctx.formatExDivPrice(u.costEx ?? u.priceExalted, u.costDiv ?? u.priceDivine, u.priceDisplay || "Check Trade");
                const gpe = u.gainPerExalt != null && Number.isFinite(Number(u.gainPerExalt))
                  ? Number(u.gainPerExalt)
                  : (px.costEx && px.costEx > 0 && u.compositeScore != null ? Number(u.compositeScore) / px.costEx : null);
                const uniqArtUrl = ctx.resolveRealItemArtUrl(u.name, u.baseName || "", u.iconUrl || "");
                return `<div class="advisor-unique-card">
                  <div class="adv-u-top">
                    ${ctx.renderArtThumbFrame(uniqArtUrl, "is-md")}
                    <div style="min-width:0;flex:1;">
                      <div class="adv-u-title">
                        <span class="adv-u-name">${ctx.escHtml(u.name)}</span>
                        <span class="pill ${px.costEx ? "pill-green" : ""} pill-xs num" title="${ctx.escHtml(px.full)}">${ctx.escHtml(px.short || u.priceDisplay || "Check Trade")}</span>
                      </div>
                      <div class="dim" style="font-size:11px;">${ctx.escHtml(u.baseName)} → <b>${ctx.escHtml(u.slotName)}</b>${u.reqLevel ? ` · Req Lv ${u.reqLevel}` : ""}${gpe != null ? ` · <span class="num">+${gpe.toFixed(2)} Score/Ex</span>` : ""}</div>
                    </div>
                  </div>
                  <div class="adv-u-gain" style="color:${CS.verdictColor(u.verdict, "app")};">${ctx.escHtml(CS.prettyVerdict(u.verdict || "UPGRADE"))}</div>
                  <div class="advisor-weights">${deltas.slice(0, 6).map(d => `<span class="adv-chip ${d.good ? "chip-good" : "chip-bad"}">${ctx.escHtml(d.txt)}</span>`).join("")}</div>
                  <div class="advisor-actions">
                    ${u.tradeUrl ? `<a href="${ctx.escHtml(u.tradeUrl)}" target="_blank" rel="noopener" class="btn btn-sm btn-brass advisor-cta">Trade 2 ↗</a>` : ""}
                  </div>
                </div>`;
              }).join("")}
            </div>` : `<div class="subbox muted" style="text-align:center;">No Uniques within your current Max Budget filter — switch budget to <b>All</b> to see all recommendations.</div>`}
          `;
        } else {
          const effLvl = Number((ctx.pobSheet && ctx.pobSheet.level) || ctx.state.level || 1);
          bodyHtml = `${errBannerHtml}${uniqBudgetBar}<div class="subbox muted" style="text-align:center;">No Unique upgrades beat your current gear at Level ${effLvl} — focus on Weighted Rare upgrades!</div>`;
        }
      } else {
        // Slot Upgrades (Top 3 cards by default + Show All Slots toggle)
        if (pobSlotAdvisorLoadingKey && !pobSlotAdvisor) {
          bodyHtml = `<div class="subbox muted" style="text-align:center;">Computing real Path of Building 2 marginal stat weights across every gear slot…</div>`;
        } else if (pobSlotAdvisorError && !pobSlotAdvisor) {
          bodyHtml = `<div class="subbox muted" style="text-align:center;">${ctx.escHtml(pobSlotAdvisorError)}</div>`;
        } else if (pobSlotAdvisor && pobSlotAdvisor.slots && pobSlotAdvisor.slots.length) {
          const slots = pobSlotAdvisor.slots;
          const badgeForHeadroom = (h) => h >= 25
            ? { lbl: "PRIORITY", cls: "pill-red", cardCls: "adv-tier-crit" }
            : (h >= 12 ? { lbl: "HIGH", cls: "pill-amber", cardCls: "adv-tier-high" }
              : (h >= 5 ? { lbl: "UPGRADE", cls: "pill-blue", cardCls: "adv-tier-med" }
                : { lbl: "SOLID", cls: "pill-green", cardCls: "adv-tier-low" }));
          const showAll = !!ctx.state.advisorShowAllSlots;
          const slotDiagIssues = (pobBuildDiagnosis && pobBuildDiagnosis.ok && Array.isArray(pobBuildDiagnosis.issues))
            ? pobBuildDiagnosis.issues : [];
          const slotDiagHealth = (pobBuildDiagnosis && Number.isFinite(Number(pobBuildDiagnosis.healthScore)))
            ? Math.round(Number(pobBuildDiagnosis.healthScore)) : null;
          const slotDiagTone = slotDiagHealth == null ? "" : (slotDiagHealth >= 85 ? "pill-green" : (slotDiagHealth >= 60 ? "pill-amber" : "pill-red"));
          const slotDiagBanner = slotDiagIssues.length
            ? `<div class="slot-diag-mini-bar">
                <span class="pill ${slotDiagTone} pill-xs num">Health ${slotDiagHealth}%</span>
                <span class="slot-diag-mini-txt"><b>${slotDiagIssues.length} build gap${slotDiagIssues.length === 1 ? "" : "s"}:</b> ${slotDiagIssues.slice(0, 3).map(i => ctx.escHtml(i.label)).join(" · ")}</span>
                <button type="button" id="slotDiagOpenShopperBtn" class="btn btn-sm btn-brass" style="padding:2px 8px;font-size:10.5px;flex-shrink:0;">Fix in Shopper</button>
              </div>`
            : "";
          const barHdr = `${slotDiagBanner}<div style="display:flex;justify-content:space-between;align-items:center;gap:8px;flex-wrap:wrap;margin-bottom:8px;">
            <div class="dim" style="font-size:11px;">Bottleneck: <b style="color:var(--gold-bright);">${ctx.escHtml(pobSlotAdvisor.worstBottleneck)}</b> · Computed in ${pobSlotAdvisor.calcMs}ms (${ctx.escHtml(pobSlotAdvisor.mode)})</div>
            <button id="toggleAllSlotsBtn" type="button" class="btn btn-sm ${showAll ? "btn-brass" : ""}">${showAll ? `Showing All ${slots.length} Slots (Switch to Top 3)` : `Show All ${slots.length} Slots`}</button>
          </div>`;

          if (!showAll) {
            bodyHtml = `${errBannerHtml}${barHdr}
              <div class="advisor-grid">
                ${slots.slice(0, 3).map(s => {
                  const b = badgeForHeadroom(s.headroomScore);
                  const slotUiK = ctx.UI_SLOT_FROM_POB[s.slotName] || s.slotName;
                  const slotEqIt = ctx.getEffectiveGearSlot(slotUiK);
                  const slotArtUrl = ctx.resolveRealItemArtUrl(s.equippedName, (slotEqIt && slotEqIt.base) || "", (slotEqIt && (slotEqIt.iconUrl || (slotEqIt.price && slotEqIt.price.iconUrl))) || "");
                  const fixesChips = Array.isArray(s.fixesIssues) && s.fixesIssues.length
                    ? `<div class="slot-fixes-row">${s.fixesIssues.map(f => `<span class="shopper-issue-chip is-fixed">${ctx.ico("wrench")} Fixes: ${ctx.escHtml(f)}</span>`).join("")}</div>`
                    : "";
                  const uniqBadge = s.isUnique ? `<span class="pill pill-amber pill-xs slot-uniq-pill">UNIQUE</span>` : "";
                  const modChips = (s.topMods || []).slice(0, 5).map(w => {
                    const short = String(w.text || "").replace("#% increased ", "+% ").replace("#% to ", "+% ").replace("Adds # to # ", "+Flat ").replace("# to maximum ", "+");
                    return `<span class="adv-chip" title="${ctx.escHtml(w.text)} (${ctx.fmtPobPct(w.dpsPct)} DPS / ${ctx.fmtPobPct(w.ehpPct)} eHP)">${ctx.escHtml(short)} (${ctx.fmtPobPct(w.totalGainPct)})</span>`;
                  }).join("");
                  return `<div class="advisor-slot-card ${b.cardCls}">
                    <div class="advisor-slot-top">
                      <span style="display:inline-flex;align-items:center;gap:7px;min-width:0;">${ctx.renderArtThumbFrame(slotArtUrl, "is-sm")}<span class="advisor-rank">#${s.rank} ${ctx.escHtml(s.slotName)}</span>${uniqBadge}</span>
                      <span class="pill pill-xs ${b.cls}">${b.lbl} · +${s.headroomScore.toFixed(1)}%</span>
                    </div>
                    <div class="advisor-cur" title="${ctx.escHtml(s.equippedName)}">${ctx.escHtml(s.equippedName)} · <span class="dim">${ctx.escHtml(s.itemCategory)}</span></div>
                    ${fixesChips}
                    <div class="advisor-why">${ctx.escHtml(s.reason)}</div>
                    <div class="advisor-weights">${modChips}</div>
                    <div class="advisor-actions">
                      <a href="${ctx.escHtml(s.tradeUrl)}" target="_blank" rel="noopener" class="btn btn-sm btn-brass advisor-cta">Trade 2 (${ctx.escHtml(parseBudgetSpec(budgetKey).label)}) ↗</a>
                      <button type="button" class="btn btn-sm open-market-slot-btn" data-mkt-slot="${ctx.escHtml(s.slotName)}" data-mkt-goal="${ctx.escHtml(s.recommendedGoal || "")}" title="Open On-Demand PoB2 Market Scan for ${ctx.escHtml(s.slotName)}">Scan Market</button>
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
                  const slotUiK = ctx.UI_SLOT_FROM_POB[s.slotName] || s.slotName;
                  const slotEqIt = ctx.getEffectiveGearSlot(slotUiK);
                  const slotArtUrl = ctx.resolveRealItemArtUrl(s.equippedName, (slotEqIt && slotEqIt.base) || "", (slotEqIt && (slotEqIt.iconUrl || (slotEqIt.price && slotEqIt.price.iconUrl))) || "");
                  const uniqBadge = s.isUnique ? `<span class="pill pill-amber pill-xs slot-uniq-pill">UNIQUE</span>` : "";
                  const fixesChips = Array.isArray(s.fixesIssues) && s.fixesIssues.length
                    ? `<div class="slot-fixes-row">${s.fixesIssues.map(f => `<span class="shopper-issue-chip is-fixed">${ctx.ico("wrench")} Fixes: ${ctx.escHtml(f)}</span>`).join("")}</div>`
                    : "";
                  const modChips = (s.topMods || []).slice(0, 4).map(w => {
                    const short = String(w.text || "").replace("#% increased ", "+% ").replace("#% to ", "+% ").replace("Adds # to # ", "+Flat ").replace("# to maximum ", "+");
                    return `<span class="adv-chip">${ctx.escHtml(short)} (${ctx.fmtPobPct(w.totalGainPct)})</span>`;
                  }).join("");
                  return `<div class="advisor-row">
                    <div class="adv-row-main">
                      <div class="adv-row-head">
                        <span class="num muted" style="width:20px;">#${s.rank}</span>
                        ${ctx.renderArtThumbFrame(slotArtUrl, "is-sm")}
                        <b style="color:var(--text);">${ctx.escHtml(s.slotName)}</b>
                        ${uniqBadge}
                        <span class="dim" style="font-size:11.5px;">${ctx.escHtml(s.equippedName)}</span>
                        <span class="pill pill-xs ${b.cls}">${b.lbl} (+${s.headroomScore.toFixed(1)}%)</span>
                      </div>
                      ${fixesChips}
                      <div class="adv-row-sub">${ctx.escHtml(s.reason)}</div>
                      <div class="advisor-weights" style="margin-top:4px;">${modChips}</div>
                    </div>
                    <div class="adv-row-btns">
                      <button type="button" class="btn btn-sm open-market-slot-btn" data-mkt-slot="${ctx.escHtml(s.slotName)}" data-mkt-goal="${ctx.escHtml(s.recommendedGoal || "")}">Scan</button>
                      <a href="${ctx.escHtml(s.tradeUrl)}" target="_blank" rel="noopener" class="btn btn-sm btn-brass">Trade 2 ↗</a>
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

      const isAdvLoading = !!(pobSlotAdvisorLoadingKey || pobUniqueAdvisorLoadingKey || pobRuneAdvisorLoadingKey || pobAnointAdvisorLoadingKey || pobBuildDiagnosisLoadingKey || marketScanLoading);
      const loadingSpinner = isAdvLoading ? " (Calculating…)" : "";
      const showModeSel = viewMode !== "uniques" && viewMode !== "market";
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
                ${Object.values(TRADE_BUDGETS).map(b => `<option value="${b.key}" ${budgetKey === b.key ? "selected" : ""}>Budget: ${ctx.escHtml(b.label)}</option>`).join("")}
                ${!isPreset ? `<option value="${ctx.escHtml(bSpec.key)}" selected>Budget: ${ctx.escHtml(bSpec.label)}</option>` : ""}
              </select>
              <div class="budget-custom-group ${!isPreset ? "is-custom" : ""}" title="Custom endgame budget (up to 500 Div)">
                <input id="advBudgetNum" type="number" min="1" max="${curUnit === "div" ? 500 : 50000}" step="1" class="budget-num-input" value="${ctx.escHtml(curVal)}" placeholder="10" aria-label="Custom slot upgrade budget amount" />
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
          ctx.state.advisorView = btn.dataset.advView;
          ctx.saveState();
          renderUpgradeAdvisor(computeGearSummary());
        };
      });
      const toggleAllBtn = document.getElementById("toggleAllSlotsBtn");
      if (toggleAllBtn) {
        toggleAllBtn.onclick = () => {
          ctx.state.advisorShowAllSlots = !ctx.state.advisorShowAllSlots;
          ctx.saveState();
          renderUpgradeAdvisor(computeGearSummary());
        };
      }
      const slotDiagOpenBtn = document.getElementById("slotDiagOpenShopperBtn");
      if (slotDiagOpenBtn) {
        slotDiagOpenBtn.onclick = () => {
          ctx.state.advisorView = "market";
          ctx.saveState();
          renderUpgradeAdvisor(computeGearSummary());
        };
      }
      card.querySelectorAll(".open-market-slot-btn").forEach(btn => {
        btn.onclick = () => {
          marketScanSlot = btn.dataset.mktSlot || "Weapon 1";
          const recG = normalizeUiShopperGoal(btn.dataset.mktGoal || "");
          if (recG) {
            marketScanGoal = recG;
            marketScanGoalUserSet = true;
          }
          marketScanPrompt = "";
          marketScanBudget = ctx.state.tradeBudget || "15ex";
          ctx.state.advisorView = "market";
          ctx.saveState();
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
          marketScanUnlockMods = [];
          marketScanUnlockNote = "";
          rerenderMktScope();
          const inp = document.getElementById("mktPromptInput");
          if (inp) inp.focus();
        };
      }
      const mktClearUnlockBtn = document.getElementById("mktClearUnlockFilterBtn");
      if (mktClearUnlockBtn) {
        mktClearUnlockBtn.onclick = () => {
          marketScanUnlockMods = [];
          marketScanUnlockNote = "";
          rerenderMktScope();
        };
      }
      const diagIssuesNow = (pobBuildDiagnosis && pobBuildDiagnosis.ok && Array.isArray(pobBuildDiagnosis.issues))
        ? pobBuildDiagnosis.issues : [];
      card.querySelectorAll("[data-diag-fix-idx]").forEach(btn => {
        btn.onclick = () => {
          const iss = diagIssuesNow[Number(btn.dataset.diagFixIdx)];
          if (!iss) return;
          if (String(iss.kind || "").toLowerCase() === "anoint") {
            ctx.state.advisorView = "augments";
            ctx.saveState();
            renderUpgradeAdvisor(computeGearSummary());
            return;
          }
          const nextGoal = normalizeUiShopperGoal(iss.goalMode) || "auto_fix";
          marketScanGoal = nextGoal;
          marketScanGoalUserSet = true;
          marketScanTargetIssueId = iss.id || "";
          marketScanUnlockMods = [];
          marketScanUnlockNote = "";
          if (Array.isArray(iss.recommendedSlots) && iss.recommendedSlots.length) {
            const firstSlot = normalizeMarketSlotForUi(iss.recommendedSlots[0]);
            if (firstSlot) marketScanSlot = firstSlot;
          }
          marketScanApplyAttrCeilings = true;
          marketScanFairSockets = true;
          marketScanAutoMaxQuality = true;
          marketScanPrompt = "";
          runMarketUpgradeScan("");
        };
      });
      const diagMaxDpsBtn = document.getElementById("diagShopMaxDpsBtn");
      if (diagMaxDpsBtn) {
        diagMaxDpsBtn.onclick = () => {
          marketScanGoal = "max_dps";
          marketScanGoalUserSet = true;
          marketScanTargetIssueId = "";
          marketScanUnlockMods = [];
          marketScanUnlockNote = "";
          marketScanPrompt = "";
          runMarketUpgradeScan("");
        };
      }
      const diagRefreshBtn = document.getElementById("diagRefreshBtn");
      if (diagRefreshBtn) diagRefreshBtn.onclick = () => ensurePobBuildDiagnosis(true);

      card.querySelectorAll("[data-mkt-goal]").forEach(btn => {
        btn.onclick = () => {
          const g = normalizeUiShopperGoal(btn.dataset.mktGoal);
          if (!g) return;
          marketScanGoal = g;
          marketScanGoalUserSet = true;
          marketScanTargetIssueId = "";
          rerenderMktScope();
        };
      });
      const quickChipsNow = viewMode === "market" ? computeLiveShopperChips() : [];
      card.querySelectorAll("[data-shopper-chip]").forEach(btn => {
        btn.onclick = () => {
          const idx = Number(btn.dataset.shopperChip);
          const ch = quickChipsNow[idx];
          if (!ch) return;
          if (ch.slot) marketScanSlot = ch.slot;
          marketScanTargetIssueId = "";
          marketScanUnlockMods = [];
          marketScanUnlockNote = "";
          marketScanPrompt = ch.prompt || "";
          runMarketUpgradeScan(marketScanPrompt);
        };
      });
      const mktInstantCb = document.getElementById("mktInstantOnlyCb");
      if (mktInstantCb) mktInstantCb.onchange = () => { marketScanInstantOnly = mktInstantCb.checked; rerenderMktScope(); };
      const mktNoCorruptCb = document.getElementById("mktNoCorruptCb");
      if (mktNoCorruptCb) mktNoCorruptCb.onchange = () => { marketScanExcludeCorrupted = mktNoCorruptCb.checked; rerenderMktScope(); };
      const mktSafeAttrsCb = document.getElementById("mktSafeAttrsCb");
      if (mktSafeAttrsCb) mktSafeAttrsCb.onchange = () => { marketScanApplyAttrCeilings = mktSafeAttrsCb.checked; rerenderMktScope(); };
      const mktFairCompareCb = document.getElementById("mktFairCompareCb");
      if (mktFairCompareCb) {
        mktFairCompareCb.onchange = () => {
          marketScanFairSockets = mktFairCompareCb.checked;
          marketScanAutoMaxQuality = mktFairCompareCb.checked;
          rerenderMktScope();
        };
      }
      const mktJewelBaseSel = document.getElementById("mktJewelBaseSel");
      if (mktJewelBaseSel) mktJewelBaseSel.onchange = () => { marketScanJewelBase = mktJewelBaseSel.value || "auto"; rerenderMktScope(); };
      const mktSlotSel = document.getElementById("mktSlotSel");
      if (mktSlotSel) mktSlotSel.onchange = () => {
        marketScanSlot = mktSlotSel.value;
        marketScanTargetIssueId = "";
        marketScanUnlockMods = [];
        marketScanUnlockNote = "";
        rerenderMktScope();
      };
      const mktLvlSel = document.getElementById("mktLvlSel");
      if (mktLvlSel) mktLvlSel.onchange = () => { marketScanLevelMode = mktLvlSel.value; rerenderMktScope(); };
      const mktMinGainSel = document.getElementById("mktMinGainSel");
      if (mktMinGainSel) mktMinGainSel.onchange = () => { marketScanMinGain = Number(mktMinGainSel.value) || 0; rerenderMktScope(); };
      const mktSortSel = document.getElementById("mktSortSel");
      if (mktSortSel) mktSortSel.onchange = () => { marketScanSort = mktSortSel.value; rerenderMktScope(); };
      const mktFitCb = document.getElementById("mktRequireFitCb");
      if (mktFitCb) mktFitCb.onchange = () => { marketScanRequireFit = mktFitCb.checked; rerenderMktScope(); };
      const mktUniqCb = document.getElementById("mktIncludeUniquesCb");
      if (mktUniqCb) mktUniqCb.onchange = () => { marketScanNonUnique = !mktUniqCb.checked; rerenderMktScope(); };
      const mktScanBtn = document.getElementById("runMarketScanBtn");
      if (mktScanBtn) mktScanBtn.onclick = () => {
        const inp = document.getElementById("mktPromptInput");
        if (inp) marketScanPrompt = inp.value;
        runMarketUpgradeScan();
      };
      const shopperEntryToCartPayload = (it) => ({
        id: it.listingId || it.id || "",
        slotName: CS.normalizeCartSlotKey(it.slotName || (marketScanResult && marketScanResult.slot) || marketScanSlot || ""),
        itemName: it.itemName || "",
        baseName: it.baseName || it.baseType || "",
        rarity: it.rarity || "Rare",
        rawText: it.itemRaw || "",
        priceDisplay: it.priceDisplay || "",
        priceEx: it.priceExalted != null ? it.priceExalted : (it.exaltedEquiv != null ? it.exaltedEquiv : null),
        priceDiv: it.priceDivine != null ? it.priceDivine : null,
        directTradeUrl: it.directTradeUrl || "",
        tradeUrl: (marketScanResult && marketScanResult.tradeUrl) || "",
        iconUrl: it.iconUrl || it.icon || "",
        source: "shopper"
      });
      card.querySelectorAll("[data-shopper-cart-key]").forEach(btn => {
        btn.onclick = () => {
          const it = shopperItemsByKey.get(btn.dataset.shopperCartKey);
          if (it && it.itemRaw) {
            pinItemToVirtualCart(shopperEntryToCartPayload(it), { toggle: true });
          }
        };
      });
      card.querySelectorAll("[data-shopper-unlock-key]").forEach(btn => {
        btn.onclick = () => {
          const it = shopperItemsByKey.get(btn.dataset.shopperUnlockKey);
          if (!it || !Array.isArray(it.unlockSteps)) return;
          const step = it.unlockSteps[Number(btn.dataset.unlockStepIdx || 0)];
          if (step) {
            triggerTwoStepUnlock(shopperEntryToCartPayload(it), step);
          }
        };
      });
      card.querySelectorAll("[data-shopper-craft-key]").forEach(btn => {
        btn.onclick = () => {
          const it = shopperItemsByKey.get(btn.dataset.shopperCraftKey);
          if (it) openShopperItemInCraftLab(it);
        };
      });
      card.querySelectorAll("[data-shopper-copy-key]").forEach(btn => {
        btn.onclick = () => {
          const it = shopperItemsByKey.get(btn.dataset.shopperCopyKey);
          if (it && it.itemRaw) ctx.copyText(it.itemRaw, `Copied "${it.itemName || "item"}" text!`);
        };
      });
      card.querySelectorAll("[data-shopper-whisper-key]").forEach(btn => {
        btn.onclick = () => {
          const it = shopperItemsByKey.get(btn.dataset.shopperWhisperKey);
          if (it && it.whisper) ctx.copyText(it.whisper, `Copied whisper for ${it.seller || "seller"} — paste in PoE 2 chat!`);
        };
      });

      const modeSel = document.getElementById("advModeSel");
      if (modeSel) {
        modeSel.onchange = () => {
          ctx.state.advisorMode = modeSel.value;
          ctx.saveState();
          ctx.clearTopAnointCache();
          if (viewMode === "market") { renderUpgradeAdvisor(computeGearSummary()); return; }
          if (viewMode === "augments") { ensurePobRuneAdvisor(true); ensurePobAnointAdvisor(true); }
          else ensurePobSlotAdvisor(true);
          if (ctx.treeState && ctx.treeState.showNodePower) ctx.ensurePobNodePower(true);
          if (selectedPaperdollSlot) fetchSlotWeightsForInspector(selectedPaperdollSlot);
        };
      }
      const budgetSel = document.getElementById("advBudgetSel");
      if (budgetSel) {
        budgetSel.onchange = () => {
          ctx.state.tradeBudget = budgetSel.value;
          ctx.saveState();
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
        ctx.state.tradeBudget = (!Number.isFinite(rawN) || rawN <= 0)
          ? "any"
          : `${Math.max(1, Math.min(unit === "div" ? 500 : 50000, rawN))}${unit}`;
        ctx.saveState();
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
          const treeData = ctx.liveTreeData;
          const found = (treeData && treeData.nodes)
            ? ((ctx.treeState && ctx.treeState.nodeByKey && ctx.treeState.nodeByKey[nid]) || treeData.nodes.find(n => (n.name || "").toLowerCase() === nm))
            : null;
          if (found) {
            ctx.setTab("tree");
            ctx.flyToNode(found);
            ctx.showToast(`Located Amulet Anoint: ${found.name}`);
          } else if (rawName) {
            ctx.copyText(rawName, `Copied "${rawName}" (off-sector) — Ctrl+F in PoE 2's passive tree!`);
          } else {
            ctx.showToast("Notable not found on loaded passive tree");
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
        ctx.renderTreeStats();
      }
      if (ctx.state.activeTab === "overview") ctx.renderOverview();
    }

    // -------------------------------------------------------------------------
    // FAIR COMPARE RESOLVER & ACTIVE COMPARE HELPERS (Shared SSOT)
    // -------------------------------------------------------------------------
    const resolveFairCompareForSlot = (cmp, slotName) => CS.resolveFairCompareForSlot(cmp, slotName);
    const isDpsWeaponSlot = (slotName, parsedItem) => CS.isDpsWeaponSlot(slotName, parsedItem);
    const shouldAutoEnableFairView = (rawDelta, fc, parsedItem, cmp = null) => CS.shouldAutoEnableFairView(rawDelta, fc, parsedItem, cmp);
    const formatFairSummary = (fc) => CS.formatFairSummary(fc);
    const formatDeltaHeadlineBits = (d) => CS.formatDeltaHeadlineBits(d);

    function getActiveCompareSlotName() {
      const item = ctx.state && ctx.state.lastEvaluated;
      if (!item) return "";
      const cmp = item.pobCompare;
      if (cmp) {
        const slots = (Array.isArray(cmp.allSlots) && cmp.allSlots.length)
          ? cmp.allSlots
          : (cmp.best ? [cmp.best] : []);
        const idx = (pobInspectorSlotIdx >= 0 && pobInspectorSlotIdx < slots.length) ? pobInspectorSlotIdx : 0;
        if (slots[idx] && slots[idx].slotName) return slots[idx].slotName;
        if (cmp.best && cmp.best.slotName) return cmp.best.slotName;
        if (cmp.bestSlot) return cmp.bestSlot;
      }
      return item._targetSlotName || "";
    }

    function isNonEquippableOrUnidentifiedItem(item) {
      if (!item || !item.raw) return true;
      if (item.unidentified || /^Unidentified$/im.test(item.raw)) return true;
      if (item.isCarvedGem || /^gem$/i.test(item.rarity || "")) return true;
      const icLow = String(item.itemClass || "").toLowerCase();
      if (/uncut.*gem/i.test(icLow) || /uncut (skill|support|spirit) gem/i.test(item.name || "")) return true;
      if (/\b(skill|support|spirit)\s+gems?\b/i.test(icLow)) return true;
      if (/\bwaystone\b|precursor tablet/i.test(icLow) || /\bprecursor tablet\b/i.test(item.displayName || "")) return true;
      if (/^currency$/i.test(item.rarity || "") || /\b(stackable currency|currency|augment|socketable|rune|soul core|omen|distilled|essence|catalyst|tablet|fragment|map fragment|ultimatum|inscribed|barya|djinn|expedition|logbook|relic|splinter|breach|delirium|ritual)\b/i.test(icLow)) return true;
      return false;
    }

    function refreshActiveCompareIfNeeded() {
      const last = ctx.state && ctx.state.lastEvaluated;
      if (!last || !last.raw) return;
      const effGear = ctx.getEffectiveGearMap();
      const matchedEntry = Object.entries(effGear).find(([, eq]) => eq && eq.raw && eq.raw === last.raw);
      if (matchedEntry) {
        const [eqKey, eqItem] = matchedEntry;
        const slotMetaEntry = (ctx.GEAR_SLOTS || []).find(s => s.key === eqKey);
        const slotLabel = (slotMetaEntry && slotMetaEntry.label) || ctx.toPobSlotName(eqKey) || eqKey;
        const hadStaleHeadline = /UPGRADE|DOWNGRADE|SIDEGRADE|BLOCKED|Cannot Equip|Calculating PoB2/i.test(last.headline || "");
        const newlyMatchedEq = last._equippedSlotKey !== eqKey;
        if (newlyMatchedEq || hadStaleHeadline) {
          last.pobCompare = null;
          last._equippedSlotKey = eqKey;
          delete last._targetSlotName;
          last.headline = `${eqItem && eqItem._fromPobImport && !(ctx.state.equippedGear && ctx.state.equippedGear[eqKey]) ? "PoB2 " : "Equipped "}${slotLabel}`;
          last.detail = "";
          last.verdictColor = "var(--gold-bright)";
          ctx.saveState();
          renderGear();
        }
        return;
      }
      if (last._equippedSlotKey) {
        delete last._equippedSlotKey;
      }
      if (isNonEquippableOrUnidentifiedItem(last)) return;
      if (!ctx.isLocalBridge || !(ctx.pobEngineStatus && ctx.pobEngineStatus.ready)) return;
      const activeSlot = getActiveCompareSlotName() || last._targetSlotName || null;
      fetchPobCompareAsync(last, false, activeSlot);
    }

    // -------------------------------------------------------------------------
    // GEAR TAB RENDER (PAPERDOLL + 3-TAB ITEM INSPECTOR + TARGET BLUEPRINTS)
    // -------------------------------------------------------------------------
    function renderGear() {
      const sum = computeGearSummary();
      const icons = window.ARC_ICONS || {};
      const effGear = ctx.getEffectiveGearMap();
      const hasPobImport = !!(ctx.pobImportState && ctx.pobImportState.nodes && ctx.pobImportState.nodes.size > 0);
      const clrAllBtn = document.getElementById("clearAllGearBtn");
      if (clrAllBtn && clrAllBtn.dataset.confirming !== "1") {
        clrAllBtn.textContent = hasPobImport ? "Clear Scanned" : "Clear";
      }

      // Single slim Vitals row + PoB2 Config popover
      renderPobConfigBar();
      renderVirtualCartDock();
      renderUpgradeAdvisor(sum);
      fetchPriceHistory(false);

      // Unified Multi-Stage Gear Set Switcher Bar (Target Build + optional My Character multi-stage)
      const gearIntel = ctx.getActiveTargetIntel();
      const gearSetBar = document.getElementById("gearTargetSetBar");
      if (gearSetBar) {
        const targetGearStageHtml = ctx.stageSwitcherMod
          ? ctx.stageSwitcherMod.renderTargetHtml(ctx, { kind: "itemSet", fallbackAny: true, compact: true })
          : "";
        const charGearStageHtml = ctx.stageSwitcherMod
          ? ctx.stageSwitcherMod.renderCharacterHtml(ctx, { kind: "itemSet", fallbackAny: true, label: "My Stage", compact: true })
          : "";
        const hasGearNotes = Boolean(gearIntel.notes && gearIntel.notes.trim().length > 0 && gearIntel.hasIntel);
        const showTargetPart = Boolean(targetGearStageHtml || (hasGearNotes && gearIntel.targetItems.length > 0));
        if (showTargetPart || charGearStageHtml) {
          gearSetBar.style.display = "flex";
          gearSetBar.innerHTML = `
            <div style="display:flex;align-items:center;gap:8px;flex-wrap:wrap;min-width:0;">
              ${showTargetPart ? `
                <span class="pill pill-pink pill-xs">Target Gear</span>
                <b style="color:var(--text);">${ctx.escHtml(gearIntel.sourceLabel || "Target Build")}</b>
                ${targetGearStageHtml}
              ` : ""}
              ${charGearStageHtml}
            </div>
            ${hasGearNotes ? `<button id="gearTargetNotesBtn" type="button" class="btn btn-sm btn-ghost">Build Notes</button>` : ""}
          `;
          if (ctx.stageSwitcherMod) ctx.stageSwitcherMod.wire(gearSetBar, ctx);
          const gnBtn = document.getElementById("gearTargetNotesBtn");
          if (gnBtn) gnBtn.onclick = () => ctx.openBuildNotesModal();
        } else {
          gearSetBar.style.display = "none";
          gearSetBar.innerHTML = "";
        }
      }

      // Target Jewels Card (shown whenever Target Build / Guide Pack defines targetJewels)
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
                <span class="dim" style="font-size:11px;">${ctx.escHtml(gearIntel.sourceLabel || "Target Build")}</span>
              </div>
            </div>
            <div class="target-jewels-grid">
              ${jewelEntries.map(([nodeId, jw], ji) => {
                const rarUp = String(jw.rarity || "RARE").toUpperCase();
                const rarPillCls = rarUp === "UNIQUE" || rarUp === "RELIC" ? "pill-rar-unique" : (rarUp === "MAGIC" ? "pill-rar-magic" : "pill-rar-rare");
                const rarTitleCls = rarUp === "UNIQUE" || rarUp === "RELIC" ? "rar-unique" : (rarUp === "MAGIC" ? "rar-magic" : "rar-rare");
                const socketNode = (ctx.treeState && ctx.treeState.nodeByKey && ctx.treeState.nodeByKey[String(nodeId)]) || null;
                const jwArtUrl = ctx.resolveRealItemArtUrl(jw.title, jw.baseName || jw.itemType || "", jw.iconUrl || "");
                return `<div class="target-jewel-tile">
                  <div class="target-jewel-top">
                    ${ctx.renderArtThumbFrame(jwArtUrl, "is-sm")}
                    <div style="min-width:0;flex:1;">
                      <div class="target-bp-title ${rarTitleCls}" style="font-size:12.5px;">${ctx.escHtml(jw.title)}</div>
                      <div class="target-bp-base">${ctx.escHtml(jw.baseName || jw.itemType || "Jewel")} · Socket #${ctx.escHtml(String(nodeId))}</div>
                    </div>
                    <span class="pill ${rarPillCls} pill-xs">${ctx.escHtml(rarUp)}</span>
                  </div>
                  ${jw.keyMods && jw.keyMods.length ? `<div class="target-jewel-mods">${jw.keyMods.slice(0, 4).map(m => `<div>${ctx.escHtml(m)}</div>`).join("")}</div>` : ""}
                  <div class="target-jewel-actions">
                    <button type="button" class="btn btn-sm btn-ghost locate-target-jewel-btn" data-jewel-node="${ctx.escHtml(String(nodeId))}" title="${socketNode ? "Fly straight to this Jewel Socket on the Passive Tree" : "Open Passive Tree"}">Locate Socket ↗</button>
                    ${jw.raw ? `<button type="button" class="btn btn-sm btn-brass compare-target-jewel-btn" data-jewel-idx="${ji}">Compare Target</button>` : ""}
                  </div>
                </div>`;
              }).join("")}
            </div>
          `;
          targetJewelsEl.querySelectorAll(".locate-target-jewel-btn").forEach(btn => {
            btn.onclick = () => {
              const nid = String(btn.dataset.jewelNode || "");
              const treeData = ctx.liveTreeData;
              const nd = (ctx.treeState && ctx.treeState.nodeByKey && ctx.treeState.nodeByKey[nid]) || (treeData && Array.isArray(treeData.nodes) ? treeData.nodes.find(n => String(n.key) === nid) : null);
              ctx.setTab("tree");
              if (nd) {
                ctx.flyToNode(nd);
                ctx.showToast(`Located Target Jewel Socket #${nid}`);
              } else {
                ctx.showToast(`Jewel Socket #${nid} not found on loaded passive tree`);
              }
            };
          });
          targetJewelsEl.querySelectorAll(".compare-target-jewel-btn").forEach(btn => {
            btn.onclick = () => {
              const entry = jewelEntries[Number(btn.dataset.jewelIdx)];
              if (!entry || !entry[1] || !entry[1].raw) return;
              ctx.state.inspectorTab = "compare";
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
          const uiKey = ctx.UI_SLOT_FROM_POB[s.slotName] || s.slotName;
          if (uiKey) slotPriorityRank.set(uiKey, { rank: idx + 1, reason: s.reason || "", headroom: s.headroomScore || 0 });
        });
      }

      // Dynamic Multi-Class PoE 2 Equipment Paperdoll (renders scanned gear OR PoB2 imported fallback)
      const sheet = ctx.pobSheet;
      const activeSlotsList = (sheet && Array.isArray(sheet.activeSlots)) ? sheet.activeSlots : [];
      const hasRing3 = activeSlotsList.includes("Ring 3") || !!effGear.Ring3;
      const pobWep2Locked = !!(sheet && sheet.weapon2Locked);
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

      const slotMeta = Object.fromEntries((ctx.GEAR_SLOTS || []).map(s => [s.key, s]));
      function renderPdSlot(key, extraCls = "", customLabel = null) {
        const s = slotMeta[key] || { key, label: customLabel || key };
        const labelTxt = customLabel || s.label;
        const scannedIt = ctx.state.equippedGear && ctx.state.equippedGear[key];
        const importedIt = !scannedIt && ctx.pobImportedGear ? ctx.pobImportedGear[key] : null;
        const it = scannedIt || importedIt;
        const advEntry = !ctx.isUtilitySlot(key) ? getAdvisorSlotEntry(key) : null;
        const tradeUrl = advEntry ? advEntry.tradeUrl : "";
        const prioRank = slotPriorityRank.get(key) || null;
        const rankPillHtml = prioRank
          ? `<span class="pd-rank-pill rank-${prioRank.rank}" title="#${prioRank.rank} Upgrade Bottleneck (+${prioRank.headroom.toFixed(1)}% headroom): ${ctx.escHtml(prioRank.reason)}">#${prioRank.rank}</span>`
          : "";
        const iconKey = /^Jewel/i.test(key) ? "Jewel" : key;
        const artSvg = (icons.slots && icons.slots[iconKey]) ? icons.slots[iconKey] : "";
        const isSel = selectedPaperdollSlot === key;
        const targetForSlot = findTargetItemForUiSlot(key);
        if (!it) {
          return `<div class="pd-slot empty ${targetForSlot ? "has-target-item" : ""} ${isSel ? "selected" : ""} ${prioRank ? "has-rank-pill" : ""} ${extraCls}" tabindex="0" role="button" data-inspect-slot="${ctx.escHtml(key)}" title="${targetForSlot ? `Empty ${ctx.escHtml(labelTxt)} · Target: ${ctx.escHtml(targetForSlot.title)} — click to view Target Gear Blueprint` : `Empty ${ctx.escHtml(labelTxt)} — click to paste or press F6 + Ctrl+C in PoE 2`}">
            ${rankPillHtml}
            ${tradeUrl ? `<div class="pd-corner-actions"><a href="${ctx.escHtml(tradeUrl)}" target="_blank" rel="noopener" class="pd-micro-btn" title="Weighted PoB2 Trade 2 upgrade for ${ctx.escHtml(labelTxt)}" onclick="event.stopPropagation()">↗</a></div>` : ""}
            ${artSvg}
            <div class="pd-kicker">${ctx.escHtml(labelTxt)}</div>
            ${targetForSlot ? `<div class="pd-target-hint">${ctx.escHtml(targetForSlot.title)}</div>` : ""}
          </div>`;
        }
        const rarLow = (it.rarity || "normal").toLowerCase();
        const rarCls = (rarLow === "unique" || rarLow === "relic") ? "rarity-unique" : (rarLow === "rare" ? "rarity-rare" : (rarLow === "magic" ? "rarity-magic" : ""));
        const impCls = importedIt ? "pob-imported" : "";
        const pobSlotKey = ctx.POB_SLOT_FROM_UI[key] || key;
        const pobSlotInfo = (ctx.pobSheet && ctx.pobSheet.equippedSlots && ctx.pobSheet.equippedSlots[pobSlotKey]) || null;
        const msLbl = itemIsRandomMs(it) ? `0–${it.randMsMax || 40}% RNG MS` : (it.moveSpeed ? `+${it.moveSpeed}% MS` : "");
        const isWepSlot = key === "Weapon" || key === "Weapon2";
        const wDps = isWepSlot
          ? (Number(it.totalDps || 0) > 0 ? Number(it.totalDps) : Number((pobSlotInfo && pobSlotInfo.weaponDps) || 0))
          : 0;
        const wAps = isWepSlot
          ? (Number(it.totalDps || 0) > 0 && Number(it.aps || 0) > 0
            ? Number(it.aps)
            : (Number((pobSlotInfo && pobSlotInfo.attackRate) || 0) || Number(it.aps || 0)))
          : 0;
        const statLine = (isWepSlot && wDps > 0)
          ? (wAps > 0 ? `${Math.round(wDps)} DPS · ${Number(wAps).toFixed(2)} APS` : `${Math.round(wDps)} DPS`)
          : [it.skillLvlTag || "", msLbl, it.life ? `+${it.life} Life` : "", it.ward ? `${it.ward} Ward` : "", (it.fireRes || it.coldRes || it.lightRes) ? `${it.totalEleRes >= 0 ? "+" : ""}${it.totalEleRes}% Res` : "", it.spirit ? `+${it.spirit} Sp` : ""].filter(Boolean).slice(0, 2).join(" · ") || (it.base || it.itemClass);
        const pdArtUrl = ctx.resolveRealItemArtUrl(it.name || it.displayName, it.base || "", it.iconUrl || (it.price && it.price.iconUrl) || "");
        const visual = ctx.renderItemArtImg(pdArtUrl, "slot-item-img", artSvg);
        const sockTotal = Math.max(Number(it.socketCount || 0), Number((pobSlotInfo && pobSlotInfo.sockets) || 0));
        const runeList = (Array.isArray(it.runes) && it.runes.length)
          ? it.runes
          : ((pobSlotInfo && Array.isArray(pobSlotInfo.runes)) ? pobSlotInfo.runes : []);
        const filledRunes = Math.min(sockTotal, runeList.length);
        const runePipsHtml = sockTotal > 0
          ? `<div class="pd-rune-pips" title="${ctx.escHtml(runeList.length ? `Socketed: ${runeList.join(", ")}` : `${sockTotal} empty rune socket${sockTotal > 1 ? "s" : ""}`)}">${Array.from({ length: Math.min(sockTotal, 4) }, (_, pi) => `<span class="pd-rune-pip ${pi < filledRunes ? "filled" : "empty"}"></span>`).join("")}</div>`
          : "";
        return `<div class="pd-slot ${rarCls} ${impCls} ${isSel ? "selected" : ""} ${prioRank ? "has-rank-pill" : ""} ${extraCls}" tabindex="0" role="button" data-inspect-slot="${ctx.escHtml(key)}" title="${ctx.escHtml(it.displayName)}${runeList.length ? ` · Runes: ${runeList.join(", ")}` : ""}${importedIt ? " (from imported PoB2 build)" : ""} — click to inspect">
          ${rankPillHtml}
          ${importedIt ? `<span class="pob-slot-tag" title="Loaded from imported PoB2 build — scan in-game with F6 to override">PoB2</span>` : ""}
          <div class="pd-corner-actions">
            ${tradeUrl ? `<a href="${ctx.escHtml(tradeUrl)}" target="_blank" rel="noopener" class="pd-micro-btn" title="Weighted PoB2 Trade 2 upgrade for ${ctx.escHtml(labelTxt)}" onclick="event.stopPropagation()">↗</a>` : ""}
            ${scannedIt ? `<button type="button" data-clear-slot="${ctx.escHtml(key)}" class="pd-micro-btn clear-slot-btn" title="Clear scanned ${ctx.escHtml(labelTxt)}" aria-label="Clear ${ctx.escHtml(labelTxt)}">×</button>` : ""}
          </div>
          ${visual}
          ${extraCls.includes("locked-conflict") ? `<div class="pill pill-red pill-xs" style="font-size:9px;padding:0 4px;margin-bottom:2px;">2H Locked</div>` : ""}
          <div class="pd-name">${ctx.escHtml(it.name || it.displayName)}</div>
          <div class="pd-stat num" title="${ctx.escHtml(statLine)}">${ctx.escHtml(statLine)}</div>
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
        activeSlotsList.includes(ctx.POB_SLOT_FROM_UI[ck]) || !!effGear[ck] || ((effGear.Belt && effGear.Belt.charmSlots || 0) >= Number(ck.slice(5)))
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
        b.onclick = async (e) => {
          e.stopPropagation();
          const clrKey = b.dataset.clearSlot;
          const clearedRaw = ctx.state.equippedGear[clrKey] && ctx.state.equippedGear[clrKey].raw;
          delete ctx.state.equippedGear[clrKey];
          if (typeof ctx.deletePobImportedGearSlot === "function") ctx.deletePobImportedGearSlot(clrKey);
          if (clrKey === "Weapon") ctx.state.equippedXbow = null;
          if (selectedPaperdollSlot === clrKey) selectedPaperdollSlot = null;
          if (ctx.state.lastEvaluated && clearedRaw && ctx.state.lastEvaluated.raw === clearedRaw) ctx.state.lastEvaluated = null;
          ctx.saveState();
          renderGear();
          await postGearEquipToServer({ slot: ctx.toPobSlotName(clrKey), raw: "" });
          ctx.syncHud();
          ctx.schedulePobResync(180);
          refreshActiveCompareIfNeeded();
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
          if (BUILD_SLOT_FOR_UI[k]) ctx.selectedBuildSlot = BUILD_SLOT_FOR_UI[k];
          const eqItem = ctx.getEffectiveGearSlot(k);
          if (!eqItem) {
            const tgtSlotItem = findTargetItemForUiSlot(k);
            if (tgtSlotItem) {
              selectedPaperdollSlot = k;
              ctx.state.lastEvaluated = null;
              ctx.renderCraftingNotesPane();
              renderGear();
              return;
            }
            const lbl = (slotMeta[k] && slotMeta[k].label) || k;
            const pasteDetails = document.getElementById("manualItemPaste") && document.getElementById("manualItemPaste").closest("details");
            if (pasteDetails) pasteDetails.open = true;
            const ta = document.getElementById("manualItemPaste");
            if (ta) ta.focus();
            ctx.showToast(`${lbl} is empty — press F6 + Ctrl+C in PoE 2 or paste item text below`);
            ctx.renderCraftingNotesPane();
            return;
          }
          selectedPaperdollSlot = k;
          pobInspectorSlotIdx = 0;
          pobInspectorUseFair = false;
          const clone = { ...eqItem, _equippedSlotKey: k };
          if (!clone.headline) clone.headline = `${eqItem._fromPobImport ? "PoB2 " : "Equipped "}${slotMeta[k] ? slotMeta[k].label : k}`;
          clone.verdictColor = "var(--gold-bright)";
          ctx.state.lastEvaluated = clone;
          fetchSlotWeightsForInspector(k);
          if (!clone.pobMatchedMods && clone.raw) fetchPobCompareAsync(clone, false, k);
          renderGear();
        };
        el.onclick = activateSlot;
        el.onkeydown = (ev) => { if (ev.key === "Enter" || ev.key === " ") { ev.preventDefault(); activateSlot(); } };
      });

      // Split 3-Tab Item Inspector: Compare | Price Check | Crafting Notes
      const inspTab = ["compare", "price", "craft"].includes(ctx.state.inspectorTab) ? ctx.state.inspectorTab : "compare";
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
      ctx.renderCraftingNotesPane();
      if (inspTab === "craft") {
        if (box) box.style.display = "none";
        if (craftPane) craftPane.style.display = "block";
        ctx.renderCraftLabPane();
        return;
      }
      if (craftPane) craftPane.style.display = "none";
      if (box) box.style.display = "block";

      const buildTargetBlueprintHtml = (slotKey) => {
        const tgtItem = slotKey ? findTargetItemForUiSlot(slotKey) : null;
        if (!tgtItem) return { html: "", tgtItem: null };
        const slotLbl = (slotMeta[slotKey] && slotMeta[slotKey].label) || ctx.toPobSlotName(slotKey) || slotKey;
        const rarUp = String(tgtItem.rarity || "RARE").toUpperCase();
        const rarPillCls = rarUp === "UNIQUE" || rarUp === "RELIC" ? "pill-rar-unique" : (rarUp === "MAGIC" ? "pill-rar-magic" : (rarUp === "NORMAL" ? "" : "pill-rar-rare"));
        const rarTitleCls = rarUp === "UNIQUE" || rarUp === "RELIC" ? "rar-unique" : (rarUp === "MAGIC" ? "rar-magic" : "rar-rare");
        const isAmuletSlot = /amulet/i.test(slotKey) || /amulet/i.test(tgtItem.slotName || "");
        const bpAnoint = isAmuletSlot ? (tgtItem.anoint || gearIntel.targetAnoint || "") : (tgtItem.anoint || "");
        const bpAnointNode = bpAnoint ? ctx.lookupAnointNodeByName(bpAnoint) : null;
        const bpOilsHtml = (bpAnointNode && bpAnointNode.recipe.length) ? bpAnointNode.recipe.slice(0, 3).map(ctx.renderEmotionChipHtml).join("") : "";
        const runesHtml = (Array.isArray(tgtItem.runes) && tgtItem.runes.length)
          ? `<div class="target-bp-submeta"><span class="dim">Runes:</span>${tgtItem.runes.map(r => `<span class="pill pill-amber pill-xs">${ctx.escHtml(r)}</span>`).join("")}</div>`
          : "";
        const anointRowHtml = bpAnoint
          ? `<div class="target-bp-submeta"><span class="dim">Target Anoint:</span><b style="color:var(--gold-bright);">${ctx.escHtml(bpAnoint)}</b>${bpOilsHtml ? `<span class="omen-emotion-chips" style="display:inline-flex;gap:4px;flex-wrap:wrap;">${bpOilsHtml}</span>` : ""}</div>`
          : "";
        const modsHtml = (Array.isArray(tgtItem.keyMods) && tgtItem.keyMods.length)
          ? `<div class="target-bp-mods">${tgtItem.keyMods.slice(0, 7).map(m => `<div>${ctx.escHtml(m)}</div>`).join("")}</div>`
          : "";
        const bpArtUrl = ctx.resolveRealItemArtUrl(tgtItem.title, tgtItem.baseName || "", tgtItem.iconUrl || "");
        const html = `
          <div class="target-blueprint-card">
            <div class="target-bp-hdr">
              <span class="target-bp-kicker">Target Gear Blueprint · ${ctx.escHtml(slotLbl)}</span>
              <div style="display:flex;align-items:center;gap:5px;">
                <span class="pill ${rarPillCls} pill-xs">${ctx.escHtml(rarUp)}</span>
                ${gearIntel.sourceLabel ? `<span class="dim" style="font-size:10.5px;">${ctx.escHtml(gearIntel.sourceLabel)}</span>` : ""}
              </div>
            </div>
            <div class="target-bp-head-row">
              ${ctx.renderArtThumbFrame(bpArtUrl, "is-md")}
              <div style="min-width:0;flex:1;">
                <div class="target-bp-title ${rarTitleCls}">${ctx.escHtml(tgtItem.title)}</div>
                ${tgtItem.baseName && tgtItem.baseName.toLowerCase() !== tgtItem.title.toLowerCase() ? `<div class="target-bp-base">${ctx.escHtml(tgtItem.baseName)}${tgtItem.itemType ? ` · ${ctx.escHtml(tgtItem.itemType)}` : ""}</div>` : (tgtItem.itemType ? `<div class="target-bp-base">${ctx.escHtml(tgtItem.itemType)}</div>` : "")}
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
            ctx.state.inspectorTab = "compare";
            evaluateItemText(tgtItem.raw, tgtItem.slotName || slotKey || null);
          };
        }
        const shopBtn = document.getElementById("shopTargetSlotBtn");
        if (shopBtn) {
          shopBtn.onclick = () => shopTargetItem(tgtItem, slotKey);
        }
      };

      // Empty Paperdoll slot selected that has a Target Gear Blueprint -> show Blueprint directly
      if (selectedPaperdollSlot && !ctx.getEffectiveGearSlot(selectedPaperdollSlot) && !ctx.state.lastEvaluated) {
        const bpOnly = buildTargetBlueprintHtml(selectedPaperdollSlot);
        if (bpOnly.tgtItem) {
          const emptySlotLbl = (slotMeta[selectedPaperdollSlot] && slotMeta[selectedPaperdollSlot].label) || selectedPaperdollSlot;
          box.innerHTML = `
            <div class="subbox muted" style="font-size:11.5px;margin-bottom:8px;">
              <b>${ctx.escHtml(emptySlotLbl)}</b> is currently empty — press <b>F6 + Ctrl+C</b> in PoE 2 to scan your item, or compare / shop the Target Blueprint below.
            </div>
            ${bpOnly.html}
          `;
          wireTargetBlueprintButtons(bpOnly.tgtItem, selectedPaperdollSlot);
          return;
        }
      }

      const item = ctx.state.lastEvaluated || effGear.Weapon || Object.values(effGear)[0];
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
        const initSlots = (initCmp && Array.isArray(initCmp.allSlots) && initCmp.allSlots.length)
          ? initCmp.allSlots
          : (initCmp && initCmp.best ? [initCmp.best] : []);
        const initRaw = initSlots[pobInspectorSlotIdx] || (initCmp && initCmp.best) || null;
        const initFc = resolveFairCompareForSlot(initCmp, initRaw && initRaw.slotName);
        pobInspectorUseFair = shouldAutoEnableFairView(initRaw, initFc, initCmp && initCmp.parsedItem, initCmp);
        pobInspectorLiveListings = null;
        pobInspectorListingsLoading = false;
      }

      const isDeltaBlocked = (deltaObj) => CS.isDeltaBlocked(deltaObj);
      const buildDeltaWarnings = (deltaObj, rawDeltaObj = null) => CS.buildDeltaWarnings(deltaObj, rawDeltaObj);

      // Real PoB2 Delta Chips & Dynamic Verdict Headline (tracks active selectedSlotIdx + useFair)
      let pobDeltaHtml = "";
      let displayedHeadline = item.headline || item.displayName;
      let displayedVerdictColor = item.verdictColor || "var(--gold-bright)";
      let displayedBlockedPill = "";
      let activeDeltaObj = null;
      let activeDeltaSlots = [];
      let activeDeltaIsBlocked = false;
      let activeBlockedReason = "";
      const cmp = item.pobCompare;
      let isSlotAlreadyEq = isAlreadyEq;
      let isUnidentified = Boolean(item.unidentified)
        || CS.isUnidentifiedCompare(cmp && cmp.best, cmp && cmp.parsedItem, item.raw);

      if (!isUnidentified && cmp && (cmp.best || (cmp.allSlots && cmp.allSlots.length))) {
        const slots = cmp.allSlots && cmp.allSlots.length ? cmp.allSlots : [cmp.best];
        activeDeltaSlots = slots;
        if (pobInspectorSlotIdx >= slots.length) pobInspectorSlotIdx = 0;
        const rawDelta = slots[pobInspectorSlotIdx] || cmp.best;
        const isSelfEquippedSlot = CS.isSelfEquippedSlot(cmp, rawDelta && rawDelta.slotName);
        isSlotAlreadyEq = isAlreadyEq || isSelfEquippedSlot;
        const fc = resolveFairCompareForSlot(cmp, rawDelta && rawDelta.slotName);
        const usingFair = Boolean(fc && pobInspectorUseFair && fc.delta);
        const d = usingFair ? fc.delta : rawDelta;
        activeDeltaObj = d || null;
        if (d) {
          const verdictUp = String(d.verdict || "").toUpperCase();
          const rawVerdict = String((rawDelta && rawDelta.verdict) || "").toUpperCase();
          if (verdictUp === "UNIDENTIFIED" || rawVerdict === "UNIDENTIFIED") {
            isUnidentified = true;
          } else {
            const rv = CS.resolveCompareVerdict(rawDelta, d, {
              isSelfEquipped: isSelfEquippedSlot,
              usingFair,
              fc,
              palette: "app",
              blockedLabel: "Cannot Equip"
            });
            const isBlocked = rv.isBlockedView;
            const isDowngrade = rv.isDowngrade;
            const isBuffItem = rv.isBuffItem;
            const warningsList = buildDeltaWarnings(d, rawDelta);
            activeDeltaIsBlocked = rv.equipBlocked;
            activeBlockedReason = warningsList.join(" · ") || "Equip blocked — check requirements or build warnings";

            // Dynamically compute headline & verdict color from active (selectedSlotIdx, useFair) evaluation
            if (isSelfEquippedSlot && !isAlreadyEq) {
              displayedHeadline = `Equipped ${d.slotName}`;
              displayedVerdictColor = "var(--gold-bright)";
            } else if (!isSlotAlreadyEq) {
              if (isBlocked) {
                displayedHeadline = `Cannot Equip → ${d.slotName}`;
                displayedVerdictColor = rv.color;
                displayedBlockedPill = `<span class="pill pill-red pill-xs" style="margin-left:6px;vertical-align:middle;">BLOCKED</span>`;
              } else if (isBuffItem && !isDowngrade) {
                // Never overwrite Flask / Charm roll hints with 0.0% SIDEGRADE
                const isFlaskCharmHint = /flask|charm/i.test(item.itemClass || "") && item.headline && !/calculating pob2|sidegrade|blocked|cannot equip|downgrade/i.test(item.headline);
                if (!isFlaskCharmHint) {
                  displayedHeadline = `${rv.label} → ${d.slotName}`;
                  displayedVerdictColor = rv.color;
                }
              } else {
                const fairSummary = usingFair ? formatFairSummary(fc) : "";
                const bitsH = formatDeltaHeadlineBits(d);
                displayedHeadline = `${rv.label}${bitsH.length ? ` · ${bitsH.join(" · ")}` : ""}${fairSummary ? ` (${fairSummary})` : ""} → ${d.slotName}`;
                displayedVerdictColor = rv.color;
              }
            }

            const chips = [];
            if (!isSlotAlreadyEq) {
              if (Math.abs(d.clearDpsPct || 0) >= 0.05) chips.push({ txt: `${ctx.fmtPobPct(d.clearDpsPct)} Clear DPS`, cls: d.clearDpsPct > 0 ? "pos" : "neg" });
              if (d.bossDpsPct != null && Math.abs(d.bossDpsPct) >= 0.05) chips.push({ txt: `${ctx.fmtPobPct(d.bossDpsPct)} Boss DPS`, cls: d.bossDpsPct > 0 ? "pos" : "neg" });
              if (Math.abs(d.ehpPct || 0) >= 0.05) chips.push({ txt: `${ctx.fmtPobPct(d.ehpPct)} eHP`, cls: d.ehpPct > 0 ? "pos" : "neg" });
              if (Math.abs(d.worstMaxHitDelta || 0) >= 1) chips.push({ txt: `${ctx.fmtPobInt(d.worstMaxHitDelta)} ${d.newWorstMaxHitType} Max Hit`, cls: d.worstMaxHitDelta > 0 ? "pos" : "neg" });
              if (d.lifeDelta) chips.push({ txt: `${ctx.fmtPobInt(d.lifeDelta)} Life`, cls: d.lifeDelta > 0 ? "pos" : "neg" });
              if (d.esDelta) chips.push({ txt: `${ctx.fmtPobInt(d.esDelta)} ES`, cls: d.esDelta > 0 ? "pos" : "neg" });
              if (d.manaDelta && Math.abs(d.manaDelta) >= 15) chips.push({ txt: `${ctx.fmtPobInt(d.manaDelta)} Mana`, cls: d.manaDelta > 0 ? "pos" : "neg" });
              if (d.manaSustainNetDelta && Math.abs(d.manaSustainNetDelta) >= 1.5) chips.push({ txt: `${d.manaSustainNetDelta >= 0 ? "+" : ""}${Number(d.manaSustainNetDelta).toFixed(1)}/s Mana`, cls: d.manaSustainNetDelta > 0 ? "pos" : "neg" });
              if (d.fireResDelta) chips.push({ txt: `${ctx.fmtPobInt(d.fireResDelta)}% Fire`, cls: d.fireResDelta > 0 ? "pos" : "neg" });
              if (d.coldResDelta) chips.push({ txt: `${ctx.fmtPobInt(d.coldResDelta)}% Cold`, cls: d.coldResDelta > 0 ? "pos" : "neg" });
              if (d.lightResDelta) chips.push({ txt: `${ctx.fmtPobInt(d.lightResDelta)}% Light`, cls: d.lightResDelta > 0 ? "pos" : "neg" });
              if (d.chaosResDelta) chips.push({ txt: `${ctx.fmtPobInt(d.chaosResDelta)}% Chaos`, cls: d.chaosResDelta > 0 ? "pos" : "neg" });
              if (d.spiritDelta) chips.push({ txt: `${ctx.fmtPobInt(d.spiritDelta)} Spirit`, cls: d.spiritDelta > 0 ? "pos" : "neg" });
              if (d.spiritUnreservedDelta && d.spiritUnreservedDelta !== d.spiritDelta) chips.push({ txt: `${ctx.fmtPobInt(d.spiritUnreservedDelta)} Free Spirit`, cls: d.spiritUnreservedDelta > 0 ? "pos" : "neg" });
              if (d.blockChanceDelta && Math.abs(d.blockChanceDelta) >= 0.5) chips.push({ txt: `${ctx.fmtPobInt(d.blockChanceDelta)}% Block`, cls: d.blockChanceDelta > 0 ? "pos" : "neg" });
              if (d.armourDelta && Math.abs(d.armourDelta) >= 25) chips.push({ txt: `${ctx.fmtPobInt(d.armourDelta)} Armour`, cls: d.armourDelta > 0 ? "pos" : "neg" });
              if (d.evasionDelta && Math.abs(d.evasionDelta) >= 25) chips.push({ txt: `${ctx.fmtPobInt(d.evasionDelta)} Evasion`, cls: d.evasionDelta > 0 ? "pos" : "neg" });
              if (d.deflectChanceDelta && Math.abs(d.deflectChanceDelta) >= 0.5) chips.push({ txt: `${ctx.fmtPobInt(d.deflectChanceDelta)}% Deflect`, cls: d.deflectChanceDelta > 0 ? "pos" : "neg" });
              if (Math.abs(d.moveSpeedDeltaPct || 0) >= 0.5) chips.push({ txt: `${ctx.fmtPobInt(d.moveSpeedDeltaPct)}% MS`, cls: d.moveSpeedDeltaPct > 0 ? "pos" : "neg" });
              if (d.hasAttrBlocker || Math.abs(d.strDelta || 0) >= 15) { if (d.strDelta) chips.push({ txt: `${ctx.fmtPobInt(d.strDelta)} STR`, cls: d.strDelta > 0 ? "pos" : "neg" }); }
              if (d.hasAttrBlocker || Math.abs(d.dexDelta || 0) >= 15) { if (d.dexDelta) chips.push({ txt: `${ctx.fmtPobInt(d.dexDelta)} DEX`, cls: d.dexDelta > 0 ? "pos" : "neg" }); }
              if (d.hasAttrBlocker || Math.abs(d.intDelta || 0) >= 15) { if (d.intDelta) chips.push({ txt: `${ctx.fmtPobInt(d.intDelta)} INT`, cls: d.intDelta > 0 ? "pos" : "neg" }); }
              if (!chips.length) {
                chips.push(isBuffItem ? { txt: "Active on Use (Flask / Charm)", cls: "cyan" } : { txt: "0.0% Exact Delta (Identical)", cls: "" });
              }
            }

            const warnHtml = (!isSlotAlreadyEq && warningsList.length)
              ? `<div class="pob-warn-box">${warningsList.map(w => `<div>${ctx.ico("warn")} ${ctx.escHtml(w)}</div>`).join("")}</div>`
              : "";
            const inspUnlockSteps = (!isSlotAlreadyEq && Array.isArray(item.pobUnlockSteps)) ? item.pobUnlockSteps : [];
            const inspUnlockHtml = inspUnlockSteps.length
              ? `<div class="shopper-unlock-bar">
                  <div class="shopper-unlock-txt">
                    <span>${ctx.ico("unlock")}</span>
                    <span><b>2-Step Unlock:</b> ${ctx.escHtml(inspUnlockSteps[0].summary || `Shop ${inspUnlockSteps[0].enablerSlot} (${inspUnlockSteps[0].label})`)}</span>
                  </div>
                  <div class="shopper-unlock-btns">
                    <button id="inspUnlockStepBtn" type="button" class="btn btn-sm btn-brass">Pin &amp; Shop ${ctx.escHtml(inspUnlockSteps[0].enablerSlot)} (${ctx.escHtml(inspUnlockSteps[0].label)}) →</button>
                  </div>
                </div>`
              : "";
            const unparsedDetail = CS.buildUnparsedModsNotice(d, cmp.parsedItem);
            const unparsedHtml = unparsedDetail
              ? `<div class="pob-caution-box">${ctx.ico("warn")} <span>${ctx.escHtml(unparsedDetail)}</span></div>`
              : "";
            const fairPotLbl = formatFairSummary(fc) || "Upgraded";
            const rawBossBit = (rawDelta && rawDelta.bossDpsPct != null && Math.abs(rawDelta.bossDpsPct) >= 0.05)
              ? ` / ${ctx.fmtPobPct(rawDelta.bossDpsPct)} Boss`
              : "";
            const rawEhpBit = (rawDelta && rawDelta.ehpPct != null)
              ? ` / ${ctx.fmtPobPct(rawDelta.ehpPct)} eHP`
              : "";
            const fairBossBit = (fc && fc.delta && fc.delta.bossDpsPct != null && Math.abs(fc.delta.bossDpsPct) >= 0.05)
              ? ` / <b style="color:${fc.delta.bossDpsPct >= 0 ? "var(--sage-bright)" : "var(--crimson-bright)"};">${ctx.fmtPobPct(fc.delta.bossDpsPct)} Boss</b>`
              : "";
            const fairHtml = fc && !isSlotAlreadyEq && !isBuffItem
              ? `<div class="pob-fair-banner">
                  <div>
                    <b style="color:var(--sage-bright);">Fair Potential (${ctx.escHtml(fairPotLbl)}):</b>
                    <span class="muted">Raw ${ctx.fmtPobPct(rawDelta.clearDpsPct)} DPS${rawBossBit}${rawEhpBit} → Upgraded: <b style="color:${fc.delta.clearDpsPct >= 0 ? "var(--sage-bright)" : "var(--crimson-bright)"};">${ctx.fmtPobPct(fc.delta.clearDpsPct)} DPS</b>${fairBossBit} / ${ctx.fmtPobPct(fc.delta.ehpPct)} eHP</span>
                  </div>
                  <button id="toggleInspFairBtn" type="button" class="btn btn-sm ${pobInspectorUseFair ? "btn-green" : ""}">${pobInspectorUseFair ? "View Raw" : "View Potential"}</button>
                </div>`
              : "";

            const swHtml = !isAlreadyEq && slots.length > 1
              ? `<div class="pob-slot-switch">${slots.map((s, idx) => `<button type="button" class="btn btn-sm ${idx === pobInspectorSlotIdx ? "btn-brass" : "btn-ghost"}" data-insp-slot-idx="${idx}">${ctx.escHtml(s.slotName)}</button>`).join("")}</div>`
              : "";
            if (swHtml || warnHtml || inspUnlockHtml || unparsedHtml || fairHtml || chips.length) {
              pobDeltaHtml = `
                ${swHtml}
                ${warnHtml}
                ${inspUnlockHtml}
                ${unparsedHtml}
                ${fairHtml}
                ${chips.length ? `<div class="pob-delta-grid">${chips.map(c => `<span class="pob-delta-chip ${c.cls}">${ctx.escHtml(c.txt)}</span>`).join("")}</div>` : ""}
              `;
            }
          }
        }
      }

      if (isUnidentified) {
        displayedHeadline = "UNIDENTIFIED — Identify in-game before comparing";
        displayedVerdictColor = "#f5b942";
        displayedBlockedPill = `<span class="pill pill-amber pill-xs" style="margin-left:6px;vertical-align:middle;">UNIDENTIFIED</span>`;
        const unidChips = [];
        const uIlvl = Number(item.ilvl || (cmp && cmp.parsedItem && cmp.parsedItem.itemLevel) || 0);
        const uSocks = Number(item.socketCount || (cmp && cmp.parsedItem && cmp.parsedItem.sockets) || 0);
        const uTierM = String(item.raw || "").match(/Unidentified\s+Item\s+Tier:\s*(\d+)/i);
        if (uIlvl > 0) unidChips.push({ txt: `iLvl ${uIlvl}`, cls: "" });
        if (uSocks > 0) unidChips.push({ txt: `${uSocks} Socket${uSocks === 1 ? "" : "s"}`, cls: "" });
        if (uTierM) unidChips.push({ txt: `Tier ${uTierM[1]} Drop`, cls: "warn" });
        pobDeltaHtml = `
          <div class="pob-caution-box">${ctx.ico("warn")} <span>Identify in-game with a Scroll of Wisdom or The Hooded One before comparing stats.</span></div>
          ${unidChips.length ? `<div class="pob-delta-grid">${unidChips.map(c => `<span class="pob-delta-chip ${c.cls}">${ctx.escHtml(c.txt)}</span>`).join("")}</div>` : ""}
        `;
      }

      const getTargetBlockInfo = (targetKey) => {
        const pobSlotName = ctx.toPobSlotName(targetKey);
        let rawSlotDelta = null;
        if (activeDeltaSlots.length) {
          const wantNorm = normalizePobSlotKeyForMatch(pobSlotName);
          rawSlotDelta = activeDeltaSlots.find(s => s && normalizePobSlotKeyForMatch(s.slotName) === wantNorm) || null;
        }
        if (rawSlotDelta) {
          const blocked = isDeltaBlocked(rawSlotDelta);
          if (!blocked) return { blocked: false, reason: "" };
          const w = buildDeltaWarnings(rawSlotDelta);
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
          return `<button class="btn btn-sm btn-red eq-target-btn" data-eq-target="${ctx.escHtml(targetKey)}" type="button" disabled style="opacity:0.78;" title="${ctx.escHtml(blk.reason)}">NEEDS RUNES/REQ — ${ctx.escHtml(label)}</button>`;
        }
        return `<button class="btn btn-sm ${isPrimary ? "btn-green " : ""}eq-target-btn" data-eq-target="${ctx.escHtml(targetKey)}" type="button">${equipPrefix ? "Equip " : ""}${ctx.escHtml(label)}</button>`;
      };

      const activePobSlotName = String((activeDeltaObj && activeDeltaObj.slotName) || "");
      const activePobSlotNorm = normalizePobSlotKeyForMatch(activePobSlotName);
      const isPrimaryEquipTarget = (targetKey, fallbackPrimary = false) => {
        if (activePobSlotNorm) {
          return normalizePobSlotKeyForMatch(ctx.toPobSlotName(targetKey)) === activePobSlotNorm;
        }
        return fallbackPrimary;
      };
      const isSwapActive = /\bSwap$/i.test(activePobSlotName);

      let eqBtns = "";
      if (isUnidentified) {
        eqBtns = "";
      } else if (!isSlotAlreadyEq) {
        if (item.slot === "Ring") {
          eqBtns = `${renderEqBtn("Ring1", "Ring 1", isPrimaryEquipTarget("Ring1", true))} ${renderEqBtn("Ring2", "Ring 2", isPrimaryEquipTarget("Ring2", false))}${hasRing3 ? ` ${renderEqBtn("Ring3", "Ring 3", isPrimaryEquipTarget("Ring3", false))}` : ""}`;
        } else if (item.slot === "OneHandWeapon") {
          eqBtns = `${renderEqBtn("Weapon", "Main Hand", isPrimaryEquipTarget("Weapon", true))}${cmpAllowsOffhand ? ` ${renderEqBtn("Weapon2", "Offhand", isPrimaryEquipTarget("Weapon2", false))}` : ""}`;
        } else if (item.slot === "Weapon" && cmpAllowsOffhand) {
          eqBtns = `${renderEqBtn("Weapon", "Main Hand", isPrimaryEquipTarget("Weapon", true))} ${renderEqBtn("Weapon2", "Offhand", isPrimaryEquipTarget("Weapon2", false))}`;
        } else if (item.isCarvedGem) {
          eqBtns = `<button id="syncInspGemBtn" class="btn btn-sm btn-green" type="button">Sync to PoB2 Skills</button>`;
        } else if (item.slot === "Flask") {
          eqBtns = `${renderEqBtn("Flask1", "Flask 1", isPrimaryEquipTarget("Flask1", true))} ${renderEqBtn("Flask2", "Flask 2", isPrimaryEquipTarget("Flask2", false))}`;
        } else if (item.slot === "Charm" || item.slot === "Charms") {
          eqBtns = allCharmSlotKeys.map((ck, ci) => renderEqBtn(ck, `Charm ${ci + 1}`, isPrimaryEquipTarget(ck, ci === 0), false)).join(" ");
        } else if (item.slot === "Jewel") {
          if (jewelSlotKeys.length > 0 && jewelSlotKeys.length <= 3) {
            eqBtns = jewelSlotKeys.map((jk, ji) => renderEqBtn(jk, `Jewel ${ji + 1}`, isPrimaryEquipTarget(jk, ji === 0))).join(" ");
          } else if (jewelSlotKeys.length > 3) {
            const initJewelKey = jewelSlotKeys.find(jk => normalizePobSlotKeyForMatch(ctx.toPobSlotName(jk)) === activePobSlotNorm) || jewelSlotKeys[0];
            const initJBlk = getTargetBlockInfo(initJewelKey);
            const jBtnHtml = initJBlk.blocked
              ? `<button id="equipJewelSelBtn" class="btn btn-sm btn-red" type="button" disabled style="opacity:0.78;" title="${ctx.escHtml(initJBlk.reason)}">NEEDS RUNES/REQ — Jewel</button>`
              : `<button id="equipJewelSelBtn" class="btn btn-sm btn-green" type="button">Equip Jewel</button>`;
            eqBtns = `<select id="jewelTargetSel" class="pob-cfg-select" aria-label="Choose jewel socket">${jewelSlotKeys.map((jk, ji) => `<option value="${ctx.escHtml(jk)}" ${jk === initJewelKey ? "selected" : ""}>Jewel ${ji + 1}</option>`).join("")}</select> ${jBtnHtml}`;
          } else {
            eqBtns = `<span class="dim" style="font-size:11px;">Allocate a Jewel Socket on your Passive Tree to equip</span>`;
          }
        } else if (item.slot === "Arm 1" || item.slot === "Leg 1" || item.slot === "Prospero's Coin 1") {
          const pairSlots = activeDeltaSlots.length > 1
            ? activeDeltaSlots.map(s => s && s.slotName).filter(Boolean)
            : [item.slot];
          eqBtns = pairSlots.map((sn, si) => renderEqBtn(sn, sn, isPrimaryEquipTarget(sn, si === 0))).join(" ");
        } else if (item.slot) {
          const lbl = (slotMeta[item.slot] && slotMeta[item.slot].label) || item.slot;
          eqBtns = renderEqBtn(item.slot, lbl, isPrimaryEquipTarget(item.slot, true));
        }
        if (isSwapActive && item.slot !== activePobSlotName && !item.isCarvedGem) {
          eqBtns = `${eqBtns ? `${eqBtns} ` : ""}${renderEqBtn(activePobSlotName, activePobSlotName, true)}`;
        }
      } else {
        const isFromPobImport = Boolean(matchedEqEntry && matchedEqEntry[1] && matchedEqEntry[1]._fromPobImport && !ctx.state.equippedGear[matchedEqEntry[0]]);
        eqBtns = `<span class="pill ${isFromPobImport ? "pill-blue" : "pill-green"} pill-xs">${isFromPobImport ? "PoB2 Build" : "Equipped"}</span>`;
      }
      const inspCartSlotName = CS.normalizeCartSlotKey(
        activePobSlotName || item._targetSlotName || (item.slot ? ctx.toPobSlotName(item.slot) : "") || ""
      );
      if (!isUnidentified && !isSlotAlreadyEq && !item.isCarvedGem && item.raw && inspCartSlotName) {
        const inspInCart = isItemInVirtualCart(inspCartSlotName, item.raw);
        eqBtns += ` <button id="inspPinCartBtn" class="btn btn-sm btn-ghost shopper-cart-btn ${inspInCart ? "is-in-cart" : ""}" type="button" title="${inspInCart ? "Remove from Virtual Swap Cart" : `Pin to Virtual Swap Cart (${inspCartSlotName}) to simulate multi-slot swaps together`}">${ctx.ico("cart")} ${inspInCart ? "In Cart" : "+ Cart"}</button>`;
      }
      if (!isUnidentified && item.isShadowLoot) {
        eqBtns += ` <button id="copyCoopPingBtn" class="btn btn-sm" type="button">Party Ping</button>`;
      }

      // Real PoB2 Marginal Weights & Single Weighted Upgrade CTA (Compare tab only)
      let swapImpactBox = "";
      if (eqSlotKey && !ctx.isUtilitySlot(eqSlotKey)) {
        const pobSlot = ctx.toPobSlotName(eqSlotKey);
        const mode = ctx.state.advisorMode || "balanced";
        const budgetKey = ctx.state.tradeBudget || "15ex";
        const cacheKey = `${ctx.pobEngineStatus.stateHash || "init"}|${pobSlot}|${mode}|${budgetKey}`;
        const swData = pobSlotWeightsCache.get(cacheKey);
        const advEntry = getAdvisorSlotEntry(eqSlotKey);
        const slotLbl = (slotMeta[eqSlotKey] && slotMeta[eqSlotKey].label) || eqSlotKey;
        const weights = (swData && swData.weights && swData.weights.weights) || (advEntry && advEntry.topMods) || [];
        const tradeUrl = (swData && swData.tradeQuery && swData.tradeQuery.url) || (advEntry && advEntry.tradeUrl) || "";
        const contribTxt = (swData && swData.weights)
          ? `Slot adds +${Math.max(0, -swData.weights.blankDeltaDpsPct).toFixed(1)}% DPS / +${Math.max(0, -swData.weights.blankDeltaEhpPct).toFixed(1)}% eHP`
          : (advEntry ? `Slot adds +${advEntry.currentDpsContributionPct.toFixed(1)}% DPS / +${advEntry.currentEhpContributionPct.toFixed(1)}% eHP` : "Computing PoB2 slot weights…");
        const chips = weights.slice(0, 6).map(w => {
          const short = String(w.text || "").replace("#% increased ", "+% ").replace("#% to ", "+% ").replace("Adds # to # ", "+Flat ").replace("# to maximum ", "+");
          return `<span class="adv-chip">${ctx.escHtml(short)} (${ctx.fmtPobPct(w.totalGainPct)})</span>`;
        }).join("");
        swapImpactBox = `
          <div class="inspector-swap-box">
            <div class="inspector-swap-hdr">
              <span class="inspector-swap-lbl">POB2 MARGINAL WEIGHTS (${ctx.escHtml(slotLbl.toUpperCase())})</span>
              <span class="dim num" style="font-size:11px;">${ctx.escHtml(contribTxt)}</span>
            </div>
            ${chips ? `<div class="advisor-weights">${chips}</div>` : ""}
            ${tradeUrl ? `<a href="${ctx.escHtml(tradeUrl)}" target="_blank" rel="noopener" class="btn btn-brass poe-trade-cta" style="text-decoration:none;text-align:center;">FIND WEIGHTED ${ctx.escHtml(slotLbl.toUpperCase())} UPGRADE (${ctx.escHtml(parseBudgetSpec(budgetKey).label)}) ↗</a>` : ""}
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
            ${openParts.length ? `<span class="pill pill-green pill-xs">${ctx.escHtml(openParts.join(" · "))}</span>` : `<span class="pill pill-xs">Full Affixes</span>`}
            ${item.parsedMods.map(pm => {
              const tCls = pm.tier === 1 ? "tier-t1" : (pm.tier === 2 ? "tier-t2" : "");
              return `<span class="tier-tag ${tCls}" title="${ctx.escHtml(pm.name)}: ${ctx.escHtml(pm.text)}">${pm.kind[0]}${pm.tier ? ` T${pm.tier}` : ""} ${ctx.escHtml(pm.name)}</span>`;
            }).join("")}
          </div>
        `;
      }

      // Price Check Tab content (cleanly isolated from Compare tab)
      let affixBlock = "";
      const matchedMods = Array.isArray(item.pobMatchedMods) ? item.pobMatchedMods : [];
      const pseudoMods = Array.isArray(item.pobPseudoMods) ? item.pobPseudoMods : [];
      const eqDefaults = Array.isArray(item.pobEquipmentDefaults) ? item.pobEquipmentDefaults : [];
      const hasAffixTradeBtn = matchedMods.length > 0 || eqDefaults.length > 0 || pseudoMods.length > 0;
      const priceRow = item.price ? `<div class="poe-price-bar">
        <span style="display:inline-flex;align-items:center;gap:6px;">${icons.coin || ""}<b>${ctx.escHtml(item.price.label)}</b> <span class="dim" style="font-size:11px;">(${ctx.escHtml(item.price.league)})</span></span>
        ${(inspTab === "price" && !hasAffixTradeBtn && (item.pobDefaultTradeUrl || item.price.tradeUrl)) ? `<a href="${ctx.escHtml(item.pobDefaultTradeUrl || item.price.tradeUrl)}" target="_blank" rel="noopener" class="btn btn-sm btn-brass" style="text-decoration:none;">Trade 2 ↗</a>` : ""}
      </div>` : "";
      if (inspTab === "price") {
        if (hasAffixTradeBtn) {
          const boundFor = (m) => CS.defaultBoundForMod(m, pobInspectorRangeMode);
          const eqBoundFor = (ed) => CS.resolveEqFilterMin(ed, pobInspectorRangeMode);
          const isUnique = rarLow === "unique" || rarLow === "relic";

          const eqPillsHtml = eqDefaults.length ? `
            <div class="eq-filter-pills">
              ${eqDefaults.map((ed, idx) => {
                const isChk = pobInspectorEqCheckedMap.has(ed.key) ? pobInspectorEqCheckedMap.get(ed.key) : !!ed.defaultChecked;
                const bv = eqBoundFor(ed);
                return `<label class="eq-filter-pill ${isChk ? "checked" : ""}">
                  <input type="checkbox" class="eq-filter-chk" data-eqkey="${ctx.escHtml(ed.key)}" data-eqidx="${idx}" ${isChk ? "checked" : ""} />
                  <span>${ctx.escHtml(ed.label)}</span>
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
              <span style="flex:1;min-width:0;color:var(--text);">${ctx.escHtml(pm.rawLine)}</span>
              ${b.lbl ? `<span class="dim num" style="font-size:10.5px;color:#9ab9ee;">${ctx.escHtml(b.lbl)}</span>` : ""}
            </label>`;
          }).join("");

          let listingsHtml = "";
          if (pobInspectorListingsLoading) {
            listingsHtml = `<div class="live-listings-box muted">Querying public PoE 2 Trade 2 listings (rate-limit safe)…</div>`;
          } else if (pobInspectorLiveListings) {
            const lr = pobInspectorLiveListings;
            if (!lr.ok) {
              listingsHtml = `<div class="live-listings-box" style="border-color:var(--crimson);color:var(--crimson-bright);">${ctx.escHtml(lr.error || "Live listings unavailable")}</div>`;
            } else if (!lr.listings || !lr.listings.length) {
              const emptyMsg = lr.error
                ? `<span style="color:var(--crimson-bright);">${ctx.ico("warn")} ${ctx.escHtml(lr.error)}</span>`
                : `0 exact matches (${lr.total} total) — relax filters or uncheck a mod.`;
              listingsHtml = `<div class="live-listings-box muted" ${lr.error ? 'style="border-color:var(--crimson);"' : ""}>${emptyMsg} ${lr.tradeUrl ? `<a href="${ctx.escHtml(lr.tradeUrl)}" target="_blank" rel="noopener" style="color:var(--gold-bright);">Open Trade 2 ↗</a>` : ""}</div>`;
            } else {
              listingsHtml = `<div class="live-listings-box">
                <div style="display:flex;justify-content:space-between;align-items:center;gap:8px;flex-wrap:wrap;">
                  <span><b style="color:var(--gold-bright);">Floor ${ctx.escHtml(lr.minPriceDisplay || "—")}</b> · Median <b>${ctx.escHtml(lr.medianPriceDisplay || "—")}</b> <span class="dim">(${lr.total} matches${lr.cached ? ", cached" : ""})</span></span>
                  ${lr.tradeUrl ? `<a href="${ctx.escHtml(lr.tradeUrl)}" target="_blank" rel="noopener" style="color:var(--gold-bright);text-decoration:none;">Open Search ↗</a>` : ""}
                </div>
                ${lr.listings.slice(0, 5).map(l => {
                  const lArt = ctx.resolveRealItemArtUrl(l.itemName || item.name || "", item.base || "", l.iconUrl || l.icon || item.iconUrl || (item.price && item.price.iconUrl) || "");
                  return `<div class="live-listing-row">
                  ${lArt ? `<img class="live-listing-thumb" src="${ctx.escHtml(lArt)}" alt="" loading="lazy" onerror="this.style.display='none'" />` : ""}
                  <span class="num" style="color:var(--gold-bright);font-weight:700;">${ctx.escHtml(l.display)}</span>
                  <span class="dim" style="flex:1;min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;">${ctx.escHtml(l.itemName || "")}${l.corrupted ? " · Corrupted" : ""}</span>
                  <span class="dim num" style="font-size:10.5px;">${ctx.escHtml(l.ageLabel || "")}</span>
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
                  <span class="affix-kind">${ctx.escHtml(catLbl)}</span>
                  <span style="flex:1;min-width:0;color:var(--text);">${ctx.escHtml(m.rawLine)}</span>
                  ${b.lbl ? `<span class="dim num" style="font-size:10.5px;color:var(--gold);">${ctx.escHtml(b.lbl)}</span>` : ""}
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

      const cmpArmour = cmp && cmp.parsedItem && cmp.parsedItem.armour;
      const baseDefBits = [];
      if (cmpArmour && cmpArmour.armour > 0) baseDefBits.push(`${cmpArmour.armour} AR`);
      if (cmpArmour && cmpArmour.evasion > 0) baseDefBits.push(`${cmpArmour.evasion} EV`);
      if (cmpArmour && cmpArmour.energyShield > 0) baseDefBits.push(`${cmpArmour.energyShield} ES`);
      const dispWard = Number((cmpArmour && cmpArmour.ward) || item.ward || 0);
      const dispBlock = Number((cmpArmour && cmpArmour.blockChance) || item.blockChance || 0);
      if (dispWard > 0) baseDefBits.push(`${dispWard} Ward`);
      if (dispBlock > 0) baseDefBits.push(`${dispBlock}% Block`);
      const baseLine = [
        item.base || item.itemClass,
        item.ilvl ? `ilvl ${item.ilvl}` : "",
        item.isWeapon ? `${item.totalDps} Sheet DPS · ${item.aps} APS` : "",
        ...baseDefBits
      ].filter(Boolean).join(" · ");
      const tabInnerBody = inspTab === "price"
        ? `${affixBlock}${priceRow}`
        : `
            <div class="poe-verdict-row">
              <div>
                <div class="poe-verdict-text" style="color:${displayedVerdictColor};">${ctx.escHtml(displayedHeadline)}${displayedBlockedPill}</div>
                ${item.advisorNote ? `<div class="muted" style="font-size:11.5px;margin-top:2px;">${ctx.escHtml(item.advisorNote)}</div>` : ""}
              </div>
              <div style="display:flex;gap:5px;flex-wrap:wrap;">${eqBtns}</div>
            </div>
            ${pobDeltaHtml}
            ${advancedTiersHtml}
            ${item.tags && item.tags.length ? `<div style="display:flex;flex-wrap:wrap;gap:5px;">${item.tags.map(t => `<span class="pill">${ctx.escHtml(t)}</span>`).join("")}</div>` : ""}
            ${swapImpactBox}
            ${priceRow}
        `;
      const bpSlotKey = selectedPaperdollSlot || eqSlotKey || (item && item.slot ? (ctx.UI_SLOT_FROM_POB[item.slot] || item.slot) : null);
      const slotBlueprint = (inspTab === "compare" && bpSlotKey) ? buildTargetBlueprintHtml(bpSlotKey) : { html: "", tgtItem: null };
      const isViewingTargetBlueprintRaw = Boolean(slotBlueprint.tgtItem && slotBlueprint.tgtItem.raw && item.raw && slotBlueprint.tgtItem.raw.trim() === item.raw.trim());

      const inspArtUrl = ctx.resolveRealItemArtUrl(item.name || item.displayName, item.base || "", item.iconUrl || (item.price && item.price.iconUrl) || "");
      const inspGemArtHtml = (!inspArtUrl && item.isCarvedGem)
        ? ctx.renderSkillGemArt(item.name || item.displayName, 36, /support/i.test(item.itemClass || ""))
        : "";
      const inspBannerVisualHtml = inspArtUrl
        ? ctx.renderArtThumbFrame(inspArtUrl, "is-lg")
        : (inspGemArtHtml ? `<span class="art-thumb-frame is-lg">${inspGemArtHtml}</span>` : "");

      box.innerHTML = `
        <div class="poe-tooltip-card ${rarCls}">
          <div class="poe-tt-banner ${inspBannerVisualHtml ? "poe-tt-banner-with-art" : ""}">
            ${inspBannerVisualHtml}
            <div class="poe-tt-titles">
              <div class="poe-tt-name">${ctx.escHtml(item.name || item.displayName)}</div>
              <div class="poe-tt-base">${ctx.escHtml(baseLine)}</div>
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
          const b = CS.defaultBoundForMod(pm, pobInspectorRangeMode);
          selectedMods.push({ statId: pm.statId, min: b.min, max: b.max });
        });
        box.querySelectorAll(".mod-trade-chk:checked").forEach(cb => {
          const m = matchedMods[Number(cb.dataset.midx)];
          if (!m) return;
          const b = CS.defaultBoundForMod(m, pobInspectorRangeMode);
          selectedMods.push({ statId: m.statId, min: b.min, max: b.max });
        });
        const equipmentFilters = {};
        let eqAny = false;
        box.querySelectorAll(".eq-filter-chk:checked").forEach(cb => {
          const ed = eqDefaults[Number(cb.dataset.eqidx)];
          if (!ed) return;
          const mn = CS.resolveEqFilterMin(ed, pobInspectorRangeMode);
          if (mn != null) {
            equipmentFilters[ed.key] = { min: mn };
            eqAny = true;
          }
        });
        const includeBaseType = !!(document.getElementById("inspExactBaseChk") && document.getElementById("inspExactBaseChk").checked);
        return {
          rawText: item.raw || null,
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
          const nextRaw = activeDeltaSlots[pobInspectorSlotIdx] || null;
          const nextFc = resolveFairCompareForSlot(cmp, nextRaw && nextRaw.slotName);
          pobInspectorUseFair = shouldAutoEnableFairView(nextRaw, nextFc, cmp && cmp.parsedItem, cmp);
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
            const r = await (await ctx.apiFetch("/api/calc/trade-url", {
              method: "POST",
              headers: { "Content-Type": "application/json" },
              body: JSON.stringify(buildInspTradePayload())
            })).json();
            if (r && r.ok && r.url) ctx.openExternalUrl(r.url);
            else ctx.showToast((r && r.error) || "Could not build Trade 2 search URL");
          } catch (e) {
            ctx.showToast(`Trade 2 error: ${e}`);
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
            const r = await (await ctx.apiFetch("/api/calc/trade-listings", {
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
        syncGemBtn.onclick = () => ctx.postPobSkills({ parseGemRaw: item.raw }, `Synced ${item.name} to PoB2 Skills`);
      }
      box.querySelectorAll(".eq-target-btn").forEach(b => {
        b.onclick = () => { if (!b.disabled) equipToSlot(item, b.dataset.eqTarget); };
      });
      const jewelTargetSel = document.getElementById("jewelTargetSel");
      const eqJewelSelBtn = document.getElementById("equipJewelSelBtn");
      if (jewelTargetSel && eqJewelSelBtn) {
        jewelTargetSel.onchange = () => {
          const blk = getTargetBlockInfo(jewelTargetSel.value);
          eqJewelSelBtn.disabled = !!blk.blocked;
          eqJewelSelBtn.classList.toggle("btn-red", !!blk.blocked);
          eqJewelSelBtn.classList.toggle("btn-green", !blk.blocked);
          eqJewelSelBtn.style.opacity = blk.blocked ? "0.78" : "";
          eqJewelSelBtn.textContent = blk.blocked ? "NEEDS RUNES/REQ — Jewel" : "Equip Jewel";
          eqJewelSelBtn.title = blk.blocked ? blk.reason : "";
        };
      }
      if (eqJewelSelBtn) {
        eqJewelSelBtn.onclick = () => {
          if (eqJewelSelBtn.disabled) return;
          const sel = document.getElementById("jewelTargetSel");
          if (sel && sel.value) equipToSlot(item, sel.value);
        };
      }
      const inspEntryForCart = () => ({
        slotName: inspCartSlotName,
        itemName: item.name || item.displayName || inspCartSlotName,
        baseName: item.base || "",
        rarity: item.rarity || "Rare",
        rawText: item.raw || "",
        priceDisplay: (item.price && item.price.found && item.price.label) ? item.price.label : "",
        priceEx: (item.price && item.price.found) ? (item.price.exalted ?? item.price.priceExalted ?? null) : null,
        priceDiv: (item.price && item.price.found) ? (item.price.divine ?? item.price.priceDivine ?? null) : null,
        tradeUrl: item.pobDefaultTradeUrl || (item.price && item.price.tradeUrl) || "",
        iconUrl: item.iconUrl || (item.price && item.price.iconUrl) || "",
        source: "inspector"
      });
      const inspPinCartBtn = document.getElementById("inspPinCartBtn");
      if (inspPinCartBtn && item && item.raw && inspCartSlotName) {
        inspPinCartBtn.onclick = () => {
          pinItemToVirtualCart(inspEntryForCart(), { toggle: true });
          renderGear();
        };
      }
      const inspUnlockStepBtn = document.getElementById("inspUnlockStepBtn");
      if (inspUnlockStepBtn && item && Array.isArray(item.pobUnlockSteps) && item.pobUnlockSteps.length) {
        inspUnlockStepBtn.onclick = () => {
          triggerTwoStepUnlock(inspEntryForCart(), item.pobUnlockSteps[0]);
        };
      }
      const ccp = document.getElementById("copyCoopPingBtn");
      if (ccp) {
        ccp.onclick = () => {
          const summary = (item.tags || []).filter(t => !t.startsWith("Co-Op")).slice(0, 3).join(", ");
          ctx.copyText(`%Picked up a ${item.rarity} ${item.itemClass} for party: ${item.displayName}${summary ? " (" + summary + ")" : ""}`, "Copied party loot callout!");
        };
      }
    }

    // -------------------------------------------------------------------------
    // EQUIP, PRICE CHECK, POB2 COMPARE, EVALUATE & AUTO-SCAN LOADOUT
    // -------------------------------------------------------------------------
    async function postGearEquipToServer(bodyObj) {
      if (!ctx.isLocalBridge) return null;
      try {
        const resp = await ctx.apiFetch("/api/gear/equip", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify(bodyObj)
        });
        const res = await resp.json();
        if (res && typeof res.stateRev === "number" && ctx.advanceServerStateRev(res.stateRev)) {
          if (typeof ctx.resetHudPostCache === "function") ctx.resetHudPostCache();
        }
        return res;
      } catch (_) {
        return null;
      }
    }

    async function equipToSlot(item, slotKey, silent = false) {
      slotKey = (ctx.UI_SLOT_FROM_POB && ctx.UI_SLOT_FROM_POB[slotKey]) || slotKey;
      // Strip pre-equip comparison deltas/headline before storing on paperdoll slot
      const stored = { ...item, pobCompare: null, pobMatchedMods: null, pobPseudoMods: null, pobEquipmentDefaults: null, headline: "", detail: "" };
      delete stored._equippedSlotKey;
      delete stored._targetSlotName;
      ctx.state.equippedGear[slotKey] = stored;
      if (slotKey === "Weapon") ctx.state.equippedXbow = stored;
      const slotMetaEntry = (ctx.GEAR_SLOTS || []).find(s => s.key === slotKey);
      const slotLabel = (slotMetaEntry && slotMetaEntry.label) || ctx.toPobSlotName(slotKey) || slotKey;
      if (ctx.state.lastEvaluated && stored.raw && ctx.state.lastEvaluated.raw === stored.raw) {
        ctx.state.lastEvaluated = {
          ...stored,
          _equippedSlotKey: slotKey,
          headline: `Equipped ${slotLabel}`,
          verdictColor: "var(--gold-bright)"
        };
        selectedPaperdollSlot = slotKey;
        pobInspectorSlotIdx = 0;
        pobInspectorUseFair = false;
        ctx.resetCraftLabCache(true);
      }
      ctx.saveState();
      if (!silent) {
        renderGear();
        ctx.renderOverview();
        ctx.showToast(`Equipped ${item.name} → ${slotLabel}`);
        if (stored.raw) {
          await postGearEquipToServer({ raw: stored.raw, slot: ctx.toPobSlotName(slotKey) });
        }
        ctx.syncHud();
        ctx.schedulePobResync(180);
      }
    }

    async function fetchPriceAsync(item) {
      if (!ctx.isLocalBridge || !item) return;
      try {
        const stackQty = CS.parseStackQty(item.raw);
        const qs = new URLSearchParams({
          name: item.name || "",
          type: item.base || "",
          rarity: item.rarity || "",
          itemClass: item.itemClass || "",
          stack: String(stackQty)
        });
        const p = await (await ctx.apiFetch(`/api/price?${qs}`, { cache: "no-store" })).json();
        if (ctx.state.lastEvaluated && ctx.state.lastEvaluated.raw === item.raw) {
          ctx.state.lastEvaluated.price = p;
          ctx.saveState(); renderGear(); ctx.syncHud();
        }
      } catch (_) {}
    }

    async function fetchPobCompareAsync(item, notifyToast = true, slotNameOverride = null) {
      if (!ctx.isLocalBridge || !item || !item.raw) return;
      const reqSeq = ++pobCompareSeq;
      const reqSlotName = slotNameOverride ? (ctx.toPobSlotName(slotNameOverride) || String(slotNameOverride).trim()) : null;
      try {
        const res = await (await ctx.apiFetch("/api/calc/compare", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify(reqSlotName ? { rawText: item.raw, slotName: reqSlotName } : { rawText: item.raw })
        })).json();
        if (reqSeq !== pobCompareSeq) return;
        // Accept structured responses with parsedItem even when cmp.error is set (e.g. Shield vs 2H Crossbow or Jewel)
        if (!res || res.booting) return;
        if (!res.ok && !(res.compare && res.compare.parsedItem)) {
          if (ctx.state.lastEvaluated && ctx.state.lastEvaluated.raw === item.raw) {
            const errMsg = res.error || (res.compare && res.compare.error) || "Could not compare item in PoB2";
            ctx.state.lastEvaluated.headline = `${item.displayName}`;
            ctx.state.lastEvaluated.advisorNote = errMsg;
            ctx.state.lastEvaluated.detail = errMsg;
            ctx.state.lastEvaluated.verdictColor = "#f5b942";
            renderGear();
          }
          return;
        }
        if (!ctx.state.lastEvaluated || ctx.state.lastEvaluated.raw !== item.raw) return;

        const cmp = res.compare || {};
        ctx.state.lastEvaluated.pobCompare = cmp;
        ctx.state.lastEvaluated.pobUnlockSteps = Array.isArray(res.unlockSteps) ? res.unlockSteps : [];
        ctx.state.lastEvaluated.pobMatchedMods = res.matchedMods || [];
        ctx.state.lastEvaluated.pobPseudoMods = res.pseudoMods || [];
        ctx.state.lastEvaluated.pobEquipmentDefaults = res.equipmentDefaults || [];
        ctx.state.lastEvaluated.pobDefaultTradeUrl = res.defaultTradeUrl || "";
        ctx.state.lastEvaluated.pobLeague = res.league || null;
        if (res.price) ctx.state.lastEvaluated.price = res.price;

        const best = cmp.best;
        // Align active slot tab to explicit reqSlotName (e.g. Compare Target Ring 2 / Jewel) or cmp.best.slotName
        if (Array.isArray(cmp.allSlots) && cmp.allSlots.length) {
          let targetIdx = -1;
          if (reqSlotName) {
            const wantNorm = normalizePobSlotKeyForMatch(reqSlotName);
            targetIdx = cmp.allSlots.findIndex(s => s && normalizePobSlotKeyForMatch(s.slotName) === wantNorm);
          }
          if (targetIdx < 0 && !item._equippedSlotKey && cmp.alreadyEquippedSlot) {
            const eqNorm = normalizePobSlotKeyForMatch(cmp.alreadyEquippedSlot);
            targetIdx = cmp.allSlots.findIndex(s => s && normalizePobSlotKeyForMatch(s.slotName) === eqNorm);
          }
          if (targetIdx < 0 && !item._equippedSlotKey && best) {
            targetIdx = cmp.allSlots.findIndex(s => s && s.slotName === best.slotName);
          }
          if (targetIdx >= 0) pobInspectorSlotIdx = targetIdx;
          else if (pobInspectorSlotIdx >= cmp.allSlots.length) pobInspectorSlotIdx = 0;
        }
        const activeSlot = (Array.isArray(cmp.allSlots) && cmp.allSlots[pobInspectorSlotIdx]) || best;
        if (activeSlot && !item._equippedSlotKey) {
          const isUnidResp = Boolean(item.unidentified) || CS.isUnidentifiedCompare(activeSlot, cmp.parsedItem, item.raw);
          const isSelfEquippedResp = CS.isSelfEquippedSlot(cmp, activeSlot.slotName);
          if (isUnidResp) {
            ctx.state.lastEvaluated.headline = "UNIDENTIFIED — Identify in-game before comparing";
            ctx.state.lastEvaluated.detail = "Identify in-game before comparing stats.";
            ctx.state.lastEvaluated.advisorNote = "Identify in-game before comparing stats.";
            ctx.state.lastEvaluated.verdictColor = "#f5b942";
            pobInspectorUseFair = false;
            if (notifyToast) ctx.showToast(ctx.state.lastEvaluated.headline);
          } else if (isSelfEquippedResp) {
            ctx.state.lastEvaluated.headline = `Equipped ${activeSlot.slotName}`;
            ctx.state.lastEvaluated.detail = `${item.displayName} (Currently Equipped)`;
            ctx.state.lastEvaluated.verdictColor = "var(--gold-bright)";
            pobInspectorUseFair = false;
          } else {
            const fc = resolveFairCompareForSlot(cmp, activeSlot.slotName);
            const promoteFair = shouldAutoEnableFairView(activeSlot, fc, cmp.parsedItem, cmp);
            pobInspectorUseFair = promoteFair;
            const shown = promoteFair ? fc.delta : activeSlot;
            const rv = CS.resolveCompareVerdict(activeSlot, shown, {
              isSelfEquipped: false,
              usingFair: promoteFair,
              fc,
              palette: "app",
              blockedLabel: "Cannot Equip"
            });
            const preserveBuffHint = !rv.isBlockedView && !rv.isDowngrade && rv.isBuffItem && /flask|charm/i.test(item.itemClass || "") && ctx.state.lastEvaluated.headline && !/calculating pob2|sidegrade|blocked|cannot equip|downgrade/i.test(ctx.state.lastEvaluated.headline);
            if (!preserveBuffHint) {
              const fairSummary = promoteFair ? formatFairSummary(fc) : "";
              const bits = rv.isBlockedView ? [] : formatDeltaHeadlineBits(shown);
              ctx.state.lastEvaluated.headline = `${rv.label}${bits.length ? ` · ${bits.join(" · ")}` : ""}${fairSummary ? ` (${fairSummary})` : ""} → ${shown.slotName}`;
              ctx.state.lastEvaluated.verdictColor = rv.color;
            }
            const detBits = [];
            if (promoteFair) detBits.push(`Raw ${ctx.fmtPobPct(activeSlot.clearDpsPct)} DPS`);
            if (shown.bossDpsPct != null && Math.abs(shown.bossDpsPct) >= 0.1) detBits.push(`Boss ${ctx.fmtPobPct(shown.bossDpsPct)}`);
            if (Math.abs(shown.worstMaxHitDelta || 0) >= 1) detBits.push(`${shown.newWorstMaxHitType} Max Hit ${ctx.fmtPobInt(shown.worstMaxHitDelta)}`);
            if (shown.coldResDelta) detBits.push(`Cold ${ctx.fmtPobInt(shown.coldResDelta)}%`);
            if (shown.fireResDelta) detBits.push(`Fire ${ctx.fmtPobInt(shown.fireResDelta)}%`);
            if (shown.lightResDelta) detBits.push(`Light ${ctx.fmtPobInt(shown.lightResDelta)}%`);
            if (shown.lifeDelta) detBits.push(`Life ${ctx.fmtPobInt(shown.lifeDelta)}`);
            if (shown.spiritDelta) detBits.push(`Spirit ${ctx.fmtPobInt(shown.spiritDelta)}`);
            if (shown.manaDelta && Math.abs(shown.manaDelta) >= 20) detBits.push(`Mana ${ctx.fmtPobInt(shown.manaDelta)}`);
            if (shown.blockChanceDelta && Math.abs(shown.blockChanceDelta) >= 0.5) detBits.push(`Block ${ctx.fmtPobInt(shown.blockChanceDelta)}%`);
            if (!preserveBuffHint) {
              ctx.state.lastEvaluated.detail = detBits.length ? detBits.join(" · ") : `${item.displayName} (vs ${shown.equippedName})`;
            }
            if (notifyToast) ctx.showToast(ctx.state.lastEvaluated.headline);
          }
        } else if (!activeSlot && cmp.error && !item._equippedSlotKey) {
          ctx.state.lastEvaluated.headline = `Cannot Equip · ${item.displayName}`;
          ctx.state.lastEvaluated.advisorNote = cmp.error;
          ctx.state.lastEvaluated.detail = cmp.error;
          ctx.state.lastEvaluated.verdictColor = "#f5b942";
          if (notifyToast) ctx.showToast(ctx.state.lastEvaluated.headline);
        }
        ctx.saveState();
        renderGear();
        fetchPriceHistory(true);
        ctx.syncHud();
      } catch (err) {
        if (reqSeq === pobCompareSeq && ctx.state.lastEvaluated && ctx.state.lastEvaluated.raw === item.raw && /Calculating PoB2 delta/i.test(ctx.state.lastEvaluated.headline || "")) {
          const errMsg = (err && err.message) ? `PoB2 compare error: ${err.message}` : "Could not compare item in PoB2";
          ctx.state.lastEvaluated.headline = `${item.displayName}`;
          ctx.state.lastEvaluated.advisorNote = errMsg;
          ctx.state.lastEvaluated.detail = errMsg;
          ctx.state.lastEvaluated.verdictColor = "#f5b942";
          renderGear();
        }
      }
    }

    function evaluateItemText(raw, targetSlotName = null) {
      return evaluateItem(raw, true, targetSlotName);
    }

    function evaluateItem(raw, fromClip = false, targetSlotName = null) {
      const item = ctx.parsePoE2Item(raw);
      if (!item) return;
      selectedPaperdollSlot = null;
      pobInspectorSlotIdx = 0;
      if (targetSlotName) item._targetSlotName = ctx.toPobSlotName(targetSlotName) || String(targetSlotName).trim();
      ctx.resetCraftLabCache(true);
      ctx.state.lastEvaluated = item;
      ctx.lastItemAlertUntil = Date.now() + 9500;
      let headline = item.displayName, detail = "", color = "#38bdf8";

      const icLow = (item.itemClass || "").toLowerCase();
      const lvl = ctx.state.level || 1;
      let isNonEquippableSpecial = false;

      // 1. Uncut Skill / Support / Spirit Gem Advisor (Guide Pack gemAdvice FIRST -> ARC -> Active PoB2 Skills)
      if (/uncut.*gem/i.test(item.itemClass) || /uncut (skill|support|spirit) gem/i.test(item.name)) {
        isNonEquippableSpecial = true;
        const gemLvlM = raw.match(/Level:\s*(\d+)/i);
        const gTier = gemLvlM ? Number(gemLvlM[1]) : (item.ilvl || 1);
        const isSupport = /support/i.test(item.itemClass + " " + item.name);
        const isSpirit = /spirit/i.test(item.itemClass + " " + item.name);
        const gemKind = isSupport ? "support" : (isSpirit ? "spirit" : "skill");
        const curLvl = Number((ctx.pobSheet && ctx.pobSheet.level) || lvl || 1);
        const guidePack = ctx.activeGuidePack;
        const packGemRules = guidePack && guidePack.gemAdvice && Array.isArray(guidePack.gemAdvice[gemKind])
          ? guidePack.gemAdvice[gemKind]
          : null;
        const matchedPackRule = packGemRules && packGemRules.length
          ? (packGemRules.find(r => curLvl <= (Number(r.maxLevel) || 100)) || packGemRules[packGemRules.length - 1])
          : null;
        const spInfoNow = isSpirit ? ctx.getStrictSpiritInfo(ctx.pobSheet) : null;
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
        } else if (ctx.isArcMercBuild()) {
          if (isSupport) {
            headline = `Uncut Support Gem (Tier ${gTier})`;
            if (curLvl < 20) {
              detail = "Cut #1: Rapid Attacks I (T1 G) · #2 Elemental Armament I (T1 R) · #3 Innervate (T1 G on Galvanic) · #4 Lightning Attunement (T1 G on Herald)";
            } else if (curLvl < 31) {
              detail = "Cut #1: Fresh Clip (T2 R on Galvanic!) · #2 Short Fuse I (T2 R on Voltaic Grenade) · #3 Mark of Siphoning I (T1 B on Voltaic Mark) · #4 Prolonged Duration I (T1 R)";
            } else {
              detail = "Cut #1: Rapid Clip (T4 R on Galvanic!) · #2 Elemental Armament II (T2 R) · #3 Fork & Mobility (T3 G on Galvanic!) · #4 Close Combat I/II (Shockburst!) · T4: Rapid Attacks II / Short Fuse II / Lightning Exposure / Grounding Rod";
            }
            item.advisorNote = "TRAPS REMOVED: Never slot Streamlined Rounds (-50% Dmg), Close Combat on Galvanic (0% >3.5m), or Fresh/Rapid Clip on 1-bolt Shockburst!";
            color = "#34d399";
          } else if (isSpirit) {
            headline = `Uncut Spirit Gem (Lvl ${gTier})`;
            if (curLvl < 31) detail = "Priority #1: Herald of Thunder (30/30 Spirit — Act 1 Freythorn; toggle ON in G!). Do NOT add Clarity (+10 Sp) or Cannibalism (+15 Sp) at 0 headroom!";
            else if (curLvl < 58) detail = "Priority #1: Herald of Thunder (30) · #2: Wind Dancer (30 → 60/60 Spirit via Act 3 Azak Bog, link Pin + Surprise Attack — both 0 Sp in 1.0!). At 100 Spirit add Clarity II (+20) + Cannibalism I (+15) = 95/100 Sp!";
            else detail = "120-Spirit Exact Setup (once gear reaches 120+ Sp): Charge Regulation (30 bare) + Combat Frenzy (30) + Herald of Thunder (30) + Wind Dancer (30) = 120/120 Spirit! (Still at 100 Sp? Stay on Herald+Wind+Clarity II+Cannibalism I = 95/100!) Keep Virtuous Barrier BARE (0 Sp)!";
            item.advisorNote = `${detail}${spWarnSuffix}`;
            color = "#38bdf8";
          } else {
            headline = `Uncut Skill Gem (Lvl ${gTier})`;
            if (curLvl < 14) detail = "Pre-14: Permafrost Bolts + Fragmentation Rounds. Save a Level 5+ Uncut Gem for Galvanic Rounds at Level 14!";
            else if (curLvl < 31) detail = "Priority #1: Galvanic Rounds (RMB Main Clear!) · #2: Voltaic Mark (T7, W) · #3: Voltaic Grenade (T7, Q)";
            else if (curLvl < 41) detail = "Priority #1: Galvanic Rounds · #2: Shockburst Shards (20% Quality THIS FIRST!) · #3: Voltaic Mark · #4: Voltaic Grenade";
            else detail = "Priority #1: Shockburst Shards (20%Q FIRST!) · #2: Voltaic Mark (20%Q 2nd) · #3: Galvanic Rounds (20%Q 3rd = +4 bolts + Trial 4 Shock Mag!) · #4: Emergency Reload · #5: Voltaic Grenade";
            item.advisorNote = detail;
            color = "#f5b942";
          }
        } else {
          const activeSkills = (ctx.pobSheet && Array.isArray(ctx.pobSheet.skills))
            ? ctx.pobSheet.skills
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
      // 1b. Carved Skill / Support / Spirit Gem (never stall in /api/calc/compare)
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
        if (ctx.isLocalBridge) {
          ctx.apiFetch("/api/waystone/evaluate", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({ rawText: raw, logInspect: true })
          }).then(r => r.json()).then(ev => {
            if (!ev || !ev.ok) return;
            if (!ctx.state.lastEvaluated || ctx.state.lastEvaluated.raw !== item.raw) return;
            const bricks = Array.isArray(ev.brickMods) ? ev.brickMods : [];
            const warns = Array.isArray(ev.warnMods) ? ev.warnMods : [];
            if (ev.isTablet) {
              ctx.state.lastEvaluated.headline = `${ev.tabletType || "Precursor"} Tablet · ${ev.tabletUses != null ? `${ev.tabletUses} uses` : "Ready"}`;
              ctx.state.lastEvaluated.detail = (ev.tabletHighlights && ev.tabletHighlights.length) ? ev.tabletHighlights.join(" · ") : (ev.suggestedAction || item.displayName);
              ctx.state.lastEvaluated.verdictColor = "#5b9ee6";
            } else if (ev.verdict === "BRICK") {
              ctx.state.lastEvaluated.headline = `BRICK WAYSTONE (T${ev.tier || "?"} · ${bricks.length} lethal mod${bricks.length === 1 ? "" : "s"})`;
              ctx.state.lastEvaluated.detail = bricks.map(m => `${m.label}: ${m.reason}`).join(" · ");
              ctx.state.lastEvaluated.verdictColor = "#f87171";
            } else if (ev.verdict === "CAUTION") {
              ctx.state.lastEvaluated.headline = `CAUTION WAYSTONE (T${ev.tier || "?"} · ${warns.length} dangerous)`;
              ctx.state.lastEvaluated.detail = warns.map(m => `${m.label}: ${m.reason}`).join(" · ");
              ctx.state.lastEvaluated.verdictColor = "#f5b942";
            } else {
              ctx.state.lastEvaluated.headline = `SAFE WAYSTONE (T${ev.tier || "?"} · +${ev.waystoneDropPct || 0}% Drop · +${ev.packSizePct || 0}% Pack)`;
              ctx.state.lastEvaluated.detail = ev.suggestedAction || "No PoB2 build-breaker mods detected.";
              ctx.state.lastEvaluated.verdictColor = "#34d399";
            }
            ctx.state.lastEvaluated.advisorNote = ev.suggestedAction || "";
            ctx.state.lastEvaluated.waystoneEval = ev;
            ctx.saveState(); renderGear(); ctx.syncHud();
            if (fromClip) ctx.showToast(ctx.state.lastEvaluated.headline);
          }).catch(() => {});
        }
      }
      // 2b. Unidentified Items (never compare hidden mods as 0.0% Sidegrade or run Flask hints)
      else if (item.unidentified) {
        isNonEquippableSpecial = true;
        headline = "UNIDENTIFIED — Identify in-game before comparing";
        detail = "Identify in-game before comparing stats.";
        item.advisorNote = detail;
        color = "#f5b942";
      }
      // 3. Flask & Charm Roll Hints (zero ilvl penalties)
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
      // 3b. Currency, Runes, Soul Cores, Augments, Omens, Distilled Emotions, Tablets, Fragments (instant live valuation)
      else if (/^currency$/i.test(item.rarity) || /\b(stackable currency|currency|augment|socketable|rune|soul core|omen|distilled|essence|catalyst|tablet|fragment|map fragment|ultimatum|inscribed|barya|djinn|expedition|logbook|relic|splinter|breach|delirium|ritual)\b/i.test(icLow)) {
        isNonEquippableSpecial = true;
        const stackM = raw.match(/^Stack Size:\s*([^\r\n]+)/im);
        headline = item.name || item.displayName;
        detail = [item.itemClass || item.rarity, stackM ? `Stack ${stackM[1].trim()}` : "", "Checking live Exalted/Divine market price…"].filter(Boolean).join(" · ");
        color = "#e7c989";
      }
      // 4. All Equippable Weapons, Armour, Jewellery, Jewels -> Real Embedded PoB2 Compare
      else {
        headline = ctx.pobEngineStatus.ready
          ? `Calculating PoB2 delta… · ${item.displayName}`
          : (item.isShadowLoot ? `Co-Op Partner Drop · ${item.itemClass}` : `${item.rarity} ${item.itemClass}`);
        detail = item.tags.slice(0, 3).join(" · ") || item.displayName;
        color = "#e7c989";
      }

      item.headline = headline; item.detail = detail; item.verdictColor = color;
      ctx.saveState(); renderGear(); ctx.syncHud();
      if (isNonEquippableSpecial) {
        if (fromClip) ctx.showToast(headline);
        fetchPriceAsync(item);
      } else if (ctx.isLocalBridge) {
        fetchPobCompareAsync(item, fromClip, targetSlotName);
      } else if (fromClip) {
        ctx.showToast(headline);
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
      const exact = slots.find(s => ctx.state.equippedGear[s] && ctx.state.equippedGear[s].raw === item.raw);
      if (exact) return mark(exact);
      // 2. First empty slot
      const empty = slots.find(s => !ctx.state.equippedGear[s]);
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
      const activeSlotsList = (ctx.pobSheet && Array.isArray(ctx.pobSheet.activeSlots)) ? ctx.pobSheet.activeSlots : [];
      const curW1 = ctx.getEffectiveGearSlot("Weapon");
      const curW2 = ctx.getEffectiveGearSlot("Weapon2");
      // Respect Giant's Blood (pobSheet.weapon2Locked === false unlocks offhand even with 2H mace/sword/axe)
      const pobAllowsOffhand = !!(ctx.pobSheet && ctx.pobSheet.weapon2Locked === false);
      const w1LocallyLocksOffhand = !!(curW1 && isTwoHandClass(curW1.itemClass) && !pobAllowsOffhand);
      const w2HasDedicatedOffhand = !!(curW2 && /shield|buckler|targe|focus|foci|quiver/i.test(curW2.itemClass || ""));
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
          if (activeSlotsList.includes(ctx.POB_SLOT_FROM_UI[ck]) || ctx.state.equippedGear[ck]) charmPool.push(ck);
        }
        return pickMultiSlot(charmPool, item, sessionSeqMap);
      }
      if (t === "Jewel") {
        const jSlots = activeSlotsList.filter(s => /^Jewel\s+/i.test(s));
        return pickMultiSlot(jSlots, item, sessionSeqMap);
      }
      return t;
    }

    async function autoEquipFromScan(raw) {
      const item = ctx.parsePoE2Item(raw);
      if (!item) return;
      // F6 Scan Mode also auto-syncs carved Skill/Support/Spirit Gems directly into PoB2 Skills
      if (/^gem$/i.test(item.rarity) && !/uncut/i.test(item.itemClass || "")) {
        ctx.postPobSkills({ parseGemRaw: raw }, `Scanned gem ${item.name}`);
        return;
      }
      const target = resolveAutoSlotKey(item, scanSessionSeq);
      if (!target) return;
      await equipToSlot(item, target, true);
      const cnt = Object.keys(ctx.state.equippedGear).length;
      item.headline = `Equipped [${cnt} slots] → ${target}`;
      item.detail = `${item.displayName}${item.tags.length ? " · " + item.tags.slice(0, 2).join(" · ") : ""}`;
      item.verdictColor = "#34d399";
      ctx.state.lastEvaluated = item;
      ctx.lastItemAlertUntil = Date.now() + 7000;
      ctx.saveState();
      renderGear();
      if (item.raw) {
        await postGearEquipToServer({ raw: item.raw, slot: ctx.toPobSlotName(target) });
      }
      ctx.syncHud();
      ctx.schedulePobResync(250);
    }

    async function importRecentLoadout(onlyMissing = false) {
      const recent = (ctx.liveServerState && ctx.liveServerState.recentClipboardItems) ? ctx.liveServerState.recentClipboardItems : [];
      if (!recent.length) {
        if (!onlyMissing) ctx.showToast("Press F6 in PoE 2 and hover equipped gear with Ctrl+C.");
        return;
      }
      const importSeq = onlyMissing ? null : new Map();
      const batchBySlot = new Map();
      let count = 0;
      for (const entry of [...recent].reverse()) {
        if (!entry || !entry.raw) continue;
        const item = ctx.parsePoE2Item(entry.raw);
        const target = resolveAutoSlotKey(item, importSeq);
        if (!item || !target) continue;
        const ex = ctx.state.equippedGear[target];
        if (!onlyMissing || !ex) {
          ctx.state.equippedGear[target] = item;
          if (target === "Weapon") ctx.state.equippedXbow = item;
          if (item.raw) batchBySlot.set(ctx.toPobSlotName(target), item.raw);
          count++;
        }
      }
      if (count > 0) {
        ctx.saveState();
        renderGear();
        if (!onlyMissing) ctx.showToast(`Imported ${count} equipped slots`);
        const batch = [...batchBySlot.entries()].map(([slot, raw]) => ({ slot, raw }));
        if (batch.length) {
          await postGearEquipToServer({ batch });
        }
        ctx.syncHud();
        ctx.schedulePobResync(250);
      }
    }

    // -------------------------------------------------------------------------
    // CROSS-WINDOW POPUP CRAFT LAB HANDOFF
    // -------------------------------------------------------------------------
    async function openCraftLabFromHandoff(rawText = null, slotName = null, ts = 0) {
      const handoffTs = Number(ts || 0);
      if (handoffTs > 0) {
        if (handoffTs <= lastCraftHandoffTs) return;
        lastCraftHandoffTs = handoffTs;
      }
      let handoffItem = null;
      const cleanSlot = slotName ? (ctx.toPobSlotName(slotName) || String(slotName).trim()) : null;
      if (rawText && typeof rawText === "string" && rawText.trim()) {
        const parsed = ctx.parsePoE2Item(rawText);
        if (parsed) {
          if (cleanSlot) parsed._targetSlotName = cleanSlot;
          ctx.state.lastEvaluated = parsed;
          selectedPaperdollSlot = null;
          pobInspectorSlotIdx = 0;
          ctx.resetCraftLabCache(true);
          handoffItem = parsed;
        }
      } else if (ctx.isLocalBridge) {
        try {
          const stObj = await (await ctx.apiFetch("/api/state", { cache: "no-store" })).json();
          if (stObj && stObj.lastEvaluatedItem && stObj.lastEvaluatedItem.raw) {
            const parsed = ctx.parsePoE2Item(stObj.lastEvaluatedItem.raw);
            if (parsed) {
              if (cleanSlot) parsed._targetSlotName = cleanSlot;
              ctx.state.lastEvaluated = parsed;
              selectedPaperdollSlot = null;
              pobInspectorSlotIdx = 0;
              ctx.resetCraftLabCache(false);
              handoffItem = parsed;
            }
          }
        } catch (_) {}
      }
      ctx.state.inspectorTab = "craft";
      ctx.saveState();
      ctx.setTab("gear");
      renderGear();
      ctx.ensureCraftAnalysis(true);
      if (handoffItem && !handoffItem.unidentified && ctx.isLocalBridge) {
        fetchPobCompareAsync(handoffItem, false, cleanSlot);
      }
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

    // -------------------------------------------------------------------------
    // EVENT BINDING (DEFERRED UNTIL CORE CALLS bindEvents())
    // -------------------------------------------------------------------------
    function bindEvents() {
      if (eventsBound) return;
      eventsBound = true;

      // PoB2 Config Popover Toggle & Gear Inspector 3-Tab Switcher
      const pobCfgTogBtn = document.getElementById("pobConfigToggleBtn");
      if (pobCfgTogBtn) {
        pobCfgTogBtn.onclick = (ev) => {
          ev.stopPropagation();
          ctx.pobConfigOpen = !ctx.pobConfigOpen;
          if (ctx.pobConfigOpen && ctx.syncCenterOpen) ctx.openSyncCenter(false);
          renderPobConfigBar();
        };
      }
      const inspTabBar = document.getElementById("inspTabBar");
      if (inspTabBar) {
        inspTabBar.querySelectorAll("[data-insp-tab]").forEach(b => {
          b.onclick = () => {
            ctx.state.inspectorTab = b.dataset.inspTab;
            ctx.saveState();
            renderGear();
          };
        });
      }

      // F6 Scan Mode Toggle & Import Recent Scanned Gear
      const toggleScanBtn = document.getElementById("toggleScanModeBtn");
      if (toggleScanBtn) {
        toggleScanBtn.onclick = () => {
          setScanModeState(!scanMode);
          if (ctx.isLocalBridge) {
            ctx.apiFetch("/api/action", {
              method: "POST",
              headers: { "Content-Type": "application/json" },
              body: JSON.stringify({ action: "toggle_scan_mode", value: scanMode })
            }).catch(() => {});
          }
          ctx.showToast(scanMode
            ? "Scan Mode ON — hover equipped gear or carved gems in PoE 2 & press Ctrl+C (F6 done)"
            : "Scan Mode OFF — back to Upgrade Compare Mode");
        };
      }
      const importRecentBtn = document.getElementById("importRecentGearBtn");
      if (importRecentBtn) {
        importRecentBtn.onclick = async () => {
          if (ctx.isLocalBridge) {
            try { ctx.liveServerState = await (await ctx.apiFetch("/api/state", { cache: "no-store" })).json(); } catch (_) {}
          }
          importRecentLoadout(false);
        };
      }

      // Clear All Scanned Gear & Manual Item Paste Evaluate
      const clearAllGearBtn = document.getElementById("clearAllGearBtn");
      if (clearAllGearBtn) {
        clearAllGearBtn.onclick = (e) => {
          ctx.confirmTwice(e.currentTarget, "Clear", async () => {
            ctx.state.equippedGear = {};
            ctx.state.equippedXbow = null;
            ctx.state.lastEvaluated = null;
            selectedPaperdollSlot = null;
            ctx.saveState();
            renderGear();
            ctx.renderOverview();
            ctx.renderSyncCenter();
            ctx.showToast(Object.keys(ctx.pobImportedGear || {}).length ? "Cleared scanned overrides (PoB2 imported gear kept)" : "Cleared all equipped gear slots");
            await postGearEquipToServer({ clearAll: true });
            ctx.syncHud();
            ctx.schedulePobResync(180);
          });
        };
      }
      const evalManualBtn = document.getElementById("evalManualBtn");
      if (evalManualBtn) {
        evalManualBtn.onclick = () => {
          const el = document.getElementById("manualItemPaste");
          const t = el ? el.value.trim() : "";
          if (!t.includes("Item Class:")) { ctx.showToast("Paste PoE 2 Ctrl+C item text"); return; }
          ctx.state.inspectorTab = "compare";
          evaluateItem(t, true);
        };
      }

      // Cross-Window Handoff from popup.html ("Full Craft Lab ↗")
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
            if (Number.isFinite(sigTs) && sigTs > 0 && sigTs > lastCraftHandoffTs) lastCraftHandoffTs = sigTs;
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

      // Recent Ctrl+D Price Checks drawer toggle
      const rpDetailsEl = document.getElementById("recentPriceChecksDetails");
      if (rpDetailsEl) {
        rpDetailsEl.addEventListener("toggle", () => {
          if (rpDetailsEl.open) fetchPriceHistory(true);
        });
      }
    }

    return {
      bindEvents,
      invalidateCaches: () => {
        pobSlotAdvisorKey = "";
        pobSlotAdvisorLoadingKey = "";
        pobSlotAdvisorError = "";
        pobUniqueAdvisorKey = "";
        pobUniqueAdvisorLoadingKey = "";
        pobUniqueAdvisorError = "";
        pobRuneAdvisorKey = "";
        pobRuneAdvisorLoadingKey = "";
        pobRuneAdvisorError = "";
        pobAnointAdvisorKey = "";
        pobAnointAdvisorLoadingKey = "";
        pobAnointAdvisorError = "";
        pobBuildDiagnosisKey = "";
        pobBuildDiagnosisLoadingKey = "";
        pobBuildDiagnosisError = "";
        pobSlotWeightsCache.clear();
        virtualCartLastStateHash = "";
        virtualCartResult = null;
      },
      isScanMode: () => scanMode,
      setScanModeState,
      getSelectedPaperdollSlot: () => selectedPaperdollSlot,
      setSelectedPaperdollSlot: (v) => { selectedPaperdollSlot = v; },
      getInspectorLiveListings: () => pobInspectorLiveListings,
      getSlotAdvisorState: () => ({ advisor: pobSlotAdvisor, loadingKey: pobSlotAdvisorLoadingKey }),
      getAnointAdvisorState: () => ({ advisor: pobAnointAdvisor, key: pobAnointAdvisorKey }),
      setMarketScanSlot: (sl) => {
        const norm = normalizeMarketSlotForUi(sl);
        if (norm) marketScanSlot = norm;
      },
      getActiveCompareSlotName,
      refreshActiveCompareIfNeeded,
      computeGearSummary,
      renderPobConfigBar,
      renderVirtualCartDock,
      getVirtualCartItems: () => virtualCartItems.slice(),
      renderUpgradeAdvisor,
      renderGear,
      fetchPriceHistory,
      ensurePobSlotAdvisor,
      ensurePobUniqueAdvisor,
      ensurePobRuneAdvisor,
      ensurePobAnointAdvisor,
      ensurePobBuildDiagnosis,
      fetchPobCompareAsync,
      evaluateItemText,
      evaluateItem,
      autoEquipFromScan,
      importRecentLoadout,
      openCraftLabFromHandoff,
    };
  };
})();
