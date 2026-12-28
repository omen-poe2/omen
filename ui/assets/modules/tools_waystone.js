/* ==========================================================================
   Omen — Waystone Danger Profile & 50/250 Stash Regex Builder
   ========================================================================== */
(() => {
  "use strict";
  window.OmenModules = window.OmenModules || {};

  window.OmenModules.createToolsWaystone = function createToolsWaystone(ctx) {
    let waystoneProfileData = null;
    let waystoneWantCatalog = [];
    let waystoneF10Slots = [];
    let waystoneBuilderMode = "waystones";
    let waystoneBuilderCustomRegex = null;
    let waystoneLoading = false;
    let waystoneError = "";
    let batchRawItems = [];
    let batchResult = null;
    let batchFilter = "all";
    let batchInputDraft = "";
    let batchLoading = false;
    let batchError = "";
    let batchPinning = false;

    function normalizeClipboardBlock(raw) {
      return String(raw || "").replace(/\r\n/g, "\n").trim();
    }

    function splitClipboardItems(text) {
      const src = normalizeClipboardBlock(text);
      if (!src) return [];
      return src
        .split(/^(?=Item Class:)/m)
        .map(s => s.trim())
        .filter(Boolean);
    }

    function isWaystoneOrTabletText(raw) {
      const t = String(raw || "");
      if (!t.trim()) return false;
      return /^Item Class:.*(?:Waystone|Tablet)/im.test(t)
        || /^Waystone Tier:\s*\d+/im.test(t)
        || /\bPrecursor Tablet\b/i.test(t);
    }

    function mergeUniqueRawBlocks(existing, incoming) {
      const seen = new Set(existing.map(normalizeClipboardBlock));
      const next = existing.slice();
      let addedCount = 0;
      let capReached = false;
      for (let i = 0; i < incoming.length; i++) {
        const blk = normalizeClipboardBlock(incoming[i]);
        if (!blk || seen.has(blk)) continue;
        if (next.length >= 60) {
          capReached = true;
          break;
        }
        seen.add(blk);
        next.push(blk);
        addedCount++;
      }
      return { next, addedCount, capReached };
    }

    function normalizeBatchVerdict(v) {
      const up = String(v || "").trim().toUpperCase();
      if (up === "BRICK") return "brick";
      if (up === "RISKY" || up === "CAUTION" || up === "DANGEROUS" || up === "WARN") return "risky";
      return "safe";
    }

    function resolveCraftAdvice(item, verdictKey) {
      const ev = (item && item.eval && typeof item.eval === "object") ? item.eval : (item || {});
      const ca = item && item.craftAdvice && typeof item.craftAdvice === "object" ? item.craftAdvice : null;
      if (ca && (ca.tag || ca.label || ca.action)) {
        return {
          tag: String(ca.tag || ca.label || ca.action).trim(),
          reason: String(ca.reason || ca.summary || "").trim()
        };
      }
      const rar = String(ev.rarity || "").trim().toLowerCase();
      if (verdictKey === "brick") {
        return ev.corrupted
          ? { tag: "Bricked — Exclude/Vendor", reason: "Corrupted with build-breaking mod; cannot reforge." }
          : { tag: "Bricked — Exclude/Reforge", reason: "Build-breaking mod detected; exclude via regex or reforge." };
      }
      if (ev.unidentified) {
        return { tag: "Identify First", reason: "Identify to check for build-breaking modifiers before slotting." };
      }
      if (ev.isTablet) {
        return { tag: "Ready to Slot", reason: "Safe Precursor Tablet ready for the Map Device." };
      }
      if (rar === "normal") {
        return { tag: "Alchemy (or Transmute -> Regal)", reason: "Normal base — upgrade to Rare for Waystone Drop & Pack Size." };
      }
      if (rar === "magic") {
        return { tag: "Regal + Exalt", reason: "Magic Waystone — Regal to Rare and fill open affixes." };
      }
      if (verdictKey === "risky") {
        return { tag: "Runnable w/ Caution", reason: "Warning mod(s) active — watch flasks and positioning." };
      }
      return { tag: "Ready to Slot", reason: "No brick mods detected — ready for the Map Device." };
    }

    async function evaluateBatchItems(rawList, showSummaryToast = false) {
      if (!ctx.isLocalBridge) {
        batchError = "Local Omen bridge offline — start the desktop app to scan Waystones.";
        renderWaystoneRegexBuilder();
        return;
      }
      const cleanList = Array.isArray(rawList) ? rawList.map(normalizeClipboardBlock).filter(Boolean) : [];
      batchRawItems = cleanList;
      if (!cleanList.length) {
        batchResult = null;
        batchError = "";
        batchLoading = false;
        renderWaystoneRegexBuilder();
        return;
      }
      batchLoading = true;
      batchError = "";
      renderWaystoneRegexBuilder();
      try {
        const res = await (await ctx.apiFetch("/api/waystone/batch", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({
            items: cleanList,
            dedupe: true,
            logInspect: false
          })
        })).json();
        if (res && res.ok) {
          batchResult = res;
          batchError = "";
          if (showSummaryToast && typeof ctx.showToast === "function") {
            const itemsArr = Array.isArray(res.items) ? res.items : (Array.isArray(res.results) ? res.results : []);
            const bCnt = Number.isFinite(Number(res.summary && res.summary.brick))
              ? Number(res.summary.brick)
              : itemsArr.filter(it => normalizeBatchVerdict((it && it.eval && it.eval.verdict) || (it && (it.verdict || it.status))) === "brick").length;
            ctx.showToast(`Scanned ${itemsArr.length} item${itemsArr.length === 1 ? "" : "s"}${bCnt > 0 ? ` (${bCnt} BRICK)` : " (0 bricks)"}`);
          }
        } else {
          batchError = (res && res.error) || "Batch Waystone evaluation failed.";
        }
      } catch (e) {
        batchError = `Batch scan error (${e && e.message ? e.message : "offline"}).`;
      } finally {
        batchLoading = false;
        renderWaystoneRegexBuilder();
      }
    }

    async function handleBatchAddFromClipboard() {
      if (!ctx.isLocalBridge || batchLoading) return;
      batchError = "";
      const candidates = [];
      if (navigator.clipboard && typeof navigator.clipboard.readText === "function") {
        try {
          const clipTxt = await navigator.clipboard.readText();
          if (clipTxt && clipTxt.trim()) candidates.push(clipTxt);
        } catch (_) {}
      }

      if (!candidates.length) {
        try {
          const res = await (await ctx.apiFetch("/api/clipboard", { cache: "no-store" })).json();
          if (res && Array.isArray(res.items) && res.items.length) {
            res.items.forEach(s => { if (typeof s === "string" && s.trim()) candidates.push(s); });
          } else if (res && typeof res.text === "string" && res.text.trim()) {
            candidates.push(res.text);
          }
        } catch (_) {}
      }

      const detected = [];
      for (let i = 0; i < candidates.length; i++) {
        const parts = splitClipboardItems(candidates[i]);
        for (let j = 0; j < parts.length; j++) {
          if (isWaystoneOrTabletText(parts[j])) detected.push(parts[j]);
        }
      }

      if (!detected.length) {
        batchError = "No Waystone or Precursor Tablet found on clipboard — hover one in PoE 2 and press Ctrl+C first.";
        if (typeof ctx.showToast === "function") {
          ctx.showToast("Copy a Waystone or Precursor Tablet in-game (Ctrl+C) first");
        }
        renderWaystoneRegexBuilder();
        return;
      }

      const { next, addedCount, capReached } = mergeUniqueRawBlocks(batchRawItems, detected);
      if (addedCount === 0 && capReached) {
        if (typeof ctx.showToast === "function") {
          ctx.showToast("Batch queue is full (60/60 max)");
        }
        return;
      }
      if (addedCount === 0 && batchResult) {
        if (typeof ctx.showToast === "function") {
          ctx.showToast("Clipboard item is already in the Batch Scan queue");
        }
        return;
      }
      if (capReached && typeof ctx.showToast === "function") {
        ctx.showToast("Batch queue reached 60/60 max — extra items skipped");
      }
      await evaluateBatchItems(next, true);
    }

    async function handlePinBatchRegex(regexText, isBatchOnly) {
      if (!ctx.isLocalBridge || !regexText || batchPinning) return;
      batchPinning = true;
      renderWaystoneRegexBuilder();
      const slotName = isBatchOnly ? "Batch Bricked Waystones" : "Waystone Exclusions";
      let pinned = false;
      try {
        const resp = await ctx.apiFetch("/api/waystone/f10-pin", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ name: slotName, mode: "waystones", text: regexText })
        });
        if (resp && resp.ok) {
          const data = await resp.json().catch(() => null);
          if (data && data.ok) {
            if (Array.isArray(data.f10RegexSlots)) {
              waystoneF10Slots = data.f10RegexSlots;
            }
            pinned = true;
            if (typeof ctx.showToast === "function") {
              ctx.showToast(`Pinned "${slotName}" to F10 ring`);
            }
          }
        }
      } catch (_) {}
      batchPinning = false;
      if (!pinned) {
        const existing = (waystoneF10Slots || []).filter(s => s && s.text !== regexText).slice(0, 5);
        await saveWaystoneProfile({ f10RegexSlots: [...existing, { name: slotName, mode: "waystones", text: regexText }] }, `Pinned "${slotName}" to F10 ring`);
        return;
      }
      renderWaystoneRegexBuilder();
    }

    async function fetchWaystoneProfile() {
      if (!ctx.isLocalBridge) {
        waystoneLoading = false;
        waystoneError = "Local Omen bridge offline — start the desktop app to load the PoB2 Waystone Profile.";
        renderWaystoneRegexBuilder();
        return;
      }
      waystoneLoading = true;
      waystoneError = "";
      renderWaystoneRegexBuilder();
      try {
        const res = await (await ctx.apiFetch("/api/waystone/profile", { cache: "no-store" })).json();
        if (res && res.ok) {
          waystoneProfileData = res;
          waystoneWantCatalog = Array.isArray(res.wantCatalog) ? res.wantCatalog : [];
          waystoneF10Slots = Array.isArray(res.f10RegexSlots) ? res.f10RegexSlots : [];
          waystoneBuilderCustomRegex = null;
          waystoneError = "";
          if (ctx.state.activeTab === "overview") ctx.renderOverview();
        } else {
          waystoneError = (res && res.error) || "Could not load Waystone danger profile.";
        }
      } catch (e) {
        waystoneError = `Could not reach Waystone profile service (${e && e.message ? e.message : "offline"}).`;
      } finally {
        waystoneLoading = false;
        renderWaystoneRegexBuilder();
      }
    }

    async function saveWaystoneProfile(patch, toastMsg = null) {
      if (!ctx.isLocalBridge) return;
      try {
        const res = await (await ctx.apiFetch("/api/waystone/profile", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify(patch)
        })).json();
        if (res && res.ok) {
          waystoneProfileData = res;
          waystoneWantCatalog = Array.isArray(res.wantCatalog) ? res.wantCatalog : waystoneWantCatalog;
          waystoneF10Slots = Array.isArray(res.f10RegexSlots) ? res.f10RegexSlots : waystoneF10Slots;
          waystoneBuilderCustomRegex = null;
          renderWaystoneRegexBuilder();
          if (ctx.state.activeTab === "overview") ctx.renderOverview();
          if (toastMsg) ctx.showToast(toastMsg);
          if (batchRawItems.length > 0 && (patch.preset || patch.overrides)) {
            evaluateBatchItems(batchRawItems, false);
          }
        }
      } catch (_) {}
    }

    async function refreshCompiledModeRegex(mode, budget) {
      if (!ctx.isLocalBridge) return;
      try {
        const res = await (await ctx.apiFetch("/api/waystone/regex", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ mode, budget })
        })).json();
        if (res && res.ok && res.regex) {
          waystoneBuilderCustomRegex = res.regex;
          renderWaystoneRegexBuilder();
        }
      } catch (_) {}
    }

    function renderWaystoneRegexBuilder() {
      const root = document.getElementById("waystoneRegexBuilderRoot");
      if (!root) return;
      const prof = waystoneProfileData && waystoneProfileData.profile ? waystoneProfileData.profile : null;
      if (!prof) {
        if (waystoneError) {
          root.innerHTML = `<div class="omen-inline-err">
            <span>${ctx.ico("warn")} ${ctx.escHtml(waystoneError)}</span>
            <button id="wsProfileRetryBtn" type="button" class="btn btn-sm">Retry</button>
          </div>`;
          const rb = document.getElementById("wsProfileRetryBtn");
          if (rb) rb.onclick = () => fetchWaystoneProfile();
        } else if (waystoneLoading) {
          root.innerHTML = ctx.renderSkeletonRows(3, "omen-skeleton-row");
        } else {
          root.innerHTML = `<div class="omen-empty-state"><span>PoB2-aware Waystone profile ready to load.</span><button id="wsProfileRetryBtn" type="button" class="btn btn-sm">Load Profile</button></div>`;
          const rb = document.getElementById("wsProfileRetryBtn");
          if (rb) rb.onclick = () => fetchWaystoneProfile();
        }
        return;
      }
      const mode = waystoneBuilderMode || "waystones";
      const budget = Number(prof.budget || 50);
      const preset = prof.preset || "auto_pob2";
      const overrides = prof.overrides || {};
      const wantMods = Array.isArray(prof.wantMods) ? prof.wantMods : [];
      const compiled = (waystoneBuilderCustomRegex && waystoneBuilderCustomRegex.mode === mode)
        ? waystoneBuilderCustomRegex
        : (mode === "vendors" ? prof.vendorRegex : (mode === "stash" ? prof.stashRegex : prof.waystoneRegex));
      const part1 = (compiled && compiled.part1) || "";
      const part2 = (compiled && compiled.part2) || "";
      const charCnt = Number((compiled && compiled.charCount) || part1.length);
      const overCnt = Number((compiled && compiled.overflowCount) || 0);
      const mods = Array.isArray(prof.mods) ? prof.mods : [];

      const rawBatchItemsList = batchResult
        ? (Array.isArray(batchResult.items) ? batchResult.items : (Array.isArray(batchResult.results) ? batchResult.results : []))
        : [];
      const queuedCount = rawBatchItemsList.length || batchRawItems.length;

      let batchBodyHtml = "";
      let activeBatchRegexText = "";
      let activeBatchPart2 = "";
      let activeBatchRegexIsBatchOnly = false;
      if (mode === "batch") {
        let safeCnt = 0;
        let riskyCnt = 0;
        let brickCnt = 0;
        let waystoneCnt = 0;
        let dropSum = 0;
        let packSum = 0;

        const decorated = rawBatchItemsList.map((it, idx) => {
          const ev = (it && it.eval && typeof it.eval === "object") ? it.eval : (it || {});
          const vKey = normalizeBatchVerdict(ev.verdict || (it && it.status));
          if (vKey === "brick") brickCnt++;
          else if (vKey === "risky") riskyCnt++;
          else safeCnt++;
          if (ev.isWaystone !== false && !ev.isTablet) {
            waystoneCnt++;
            const dp = Number(ev.waystoneDropPct);
            if (Number.isFinite(dp) && dp > 0) dropSum += dp;
            const ps = Number(ev.packSizePct);
            if (Number.isFinite(ps) && ps > 0) packSum += ps;
          }
          const origIdx = Number.isInteger(it && it.sourceIndex)
            ? it.sourceIndex
            : (Number.isInteger(it && it.index) ? it.index : idx);
          return { item: it || {}, ev, vKey, idx, origIdx };
        });

        const totalCnt = decorated.length;
        const summaryObj = (batchResult && batchResult.summary && typeof batchResult.summary === "object") ? batchResult.summary : null;
        const rawAvgDrop = summaryObj && summaryObj.avgWaystoneDropPct != null ? summaryObj.avgWaystoneDropPct : (batchResult && batchResult.avgWaystoneDropPct);
        const rawAvgPack = summaryObj && summaryObj.avgPackSizePct != null ? summaryObj.avgPackSizePct : (batchResult && batchResult.avgPackSizePct);
        const calcBatchAvg = (sum, cnt) => {
          if (cnt <= 0 || sum <= 0) return null;
          const r = Math.round(sum / cnt);
          return r > 0 ? r : null;
        };
        const avgDrop = (Number.isFinite(Number(rawAvgDrop)) && Number(rawAvgDrop) > 0)
          ? Math.round(Number(rawAvgDrop))
          : calcBatchAvg(dropSum, waystoneCnt);
        const avgPack = (Number.isFinite(Number(rawAvgPack)) && Number(rawAvgPack) > 0)
          ? Math.round(Number(rawAvgPack))
          : calcBatchAvg(packSum, waystoneCnt);
        const avgParts = [];
        if (avgDrop != null) avgParts.push(`Avg +${avgDrop}% Drop`);
        if (avgPack != null) avgParts.push(`+${avgPack}% Pack`);

        const use250 = budget >= 250;
        const batchOnlyObj = batchResult
          && (use250
            ? (batchResult.batchOnlyRegex250 || batchResult.batchOnlyRegex50 || batchResult.batchOnlyRegex)
            : (batchResult.batchOnlyRegex50 || batchResult.batchOnlyRegex));
        const fallbackRegObj = (batchResult && (use250 ? (batchResult.regex250 || batchResult.regex50) : batchResult.regex50))
          || prof.waystoneRegex
          || null;
        if (brickCnt > 0 && batchOnlyObj && batchOnlyObj.part1) {
          activeBatchRegexText = String(batchOnlyObj.part1);
          activeBatchRegexIsBatchOnly = true;
        } else if (fallbackRegObj && fallbackRegObj.part1) {
          activeBatchRegexText = String(fallbackRegObj.part1);
          activeBatchRegexIsBatchOnly = false;
        }
        const activeRegObj = activeBatchRegexIsBatchOnly ? batchOnlyObj : fallbackRegObj;
        activeBatchPart2 = (activeRegObj && activeRegObj.part2) ? String(activeRegObj.part2) : "";
        const batchRegChars = Number((activeRegObj && activeRegObj.charCount) || activeBatchRegexText.length);
        const batchRegBudget = Number((activeRegObj && activeRegObj.budget) || (use250 ? 250 : 50));
        const batchRegOverflow = Number((activeRegObj && activeRegObj.overflowCount) || 0);

        const filteredRows = decorated.filter(entry => batchFilter === "all" || entry.vKey === batchFilter);

        const rowsHtml = filteredRows.length
          ? filteredRows.map(entry => {
              const it = entry.item;
              const ev = entry.ev;
              const vKey = entry.vKey;
              const vLabel = vKey === "brick" ? "BRICK" : (vKey === "risky" ? "RISKY" : "SAFE");
              const vPillCls = vKey === "brick" ? "pill-red" : (vKey === "risky" ? "pill-amber" : "pill-green");
              const dispName = ev.name || ev.baseType || (ev.isTablet ? "Precursor Tablet" : "Waystone");
              const rarTxt = String(ev.rarity || "").trim();
              const rarLow = rarTxt.toLowerCase();
              const rarCls = rarLow === "unique" ? "is-unique" : (rarLow === "rare" ? "is-rare" : (rarLow === "magic" ? "is-magic" : "is-normal"));
              const tierHtml = !ev.isTablet && Number(ev.tier) > 0
                ? `<span class="ws-batch-tier pill pill-blue pill-xs num">T${Number(ev.tier)}</span>`
                : (ev.isTablet ? `<span class="ws-batch-tier pill pill-xs">${ctx.escHtml(ev.tabletType || "Tablet")}</span>` : "");
              const rarHtml = rarTxt
                ? `<span class="ws-batch-rarity ${rarCls} pill pill-xs">${ctx.escHtml(rarTxt)}</span>`
                : "";

              const statChips = [];
              if (!ev.isTablet) {
                if (Number(ev.waystoneDropPct) > 0) statChips.push(`<span class="ws-batch-chip is-stat num">+${Number(ev.waystoneDropPct)}% Drop</span>`);
                if (Number(ev.packSizePct) > 0) statChips.push(`<span class="ws-batch-chip is-stat num">+${Number(ev.packSizePct)}% Pack</span>`);
                if (Number(ev.itemRarityPct) > 0) statChips.push(`<span class="ws-batch-chip is-stat num">+${Number(ev.itemRarityPct)}% Rarity</span>`);
                if (Number(ev.itemQuantityPct) > 0) statChips.push(`<span class="ws-batch-chip is-stat num">+${Number(ev.itemQuantityPct)}% Qty</span>`);
                if (ev.revivesAvailable != null) statChips.push(`<span class="ws-batch-chip is-stat num">${Number(ev.revivesAvailable)} Revive${Number(ev.revivesAvailable) === 1 ? "" : "s"}</span>`);
              } else {
                if (ev.tabletUses != null) statChips.push(`<span class="ws-batch-chip is-stat num">${Number(ev.tabletUses)} Uses</span>`);
                if (ev.tabletMapsInRange != null) statChips.push(`<span class="ws-batch-chip is-stat num">${Number(ev.tabletMapsInRange)} Maps</span>`);
              }
              if (ev.corrupted) statChips.push(`<span class="ws-batch-chip is-brick">Corrupted</span>`);
              if (ev.unidentified) statChips.push(`<span class="ws-batch-chip is-warn">Unidentified</span>`);

              const bMods = Array.isArray(ev.brickMods) ? ev.brickMods : [];
              const wMods = Array.isArray(ev.warnMods) ? ev.warnMods : [];
              const modChips = [
                ...bMods.map(m => `<span class="ws-batch-chip is-brick" title="${ctx.escHtml(m.reason || m.matchedLine || m.label)}">${ctx.ico("x")} ${ctx.escHtml(m.label)}</span>`),
                ...wMods.map(m => `<span class="ws-batch-chip is-warn" title="${ctx.escHtml(m.reason || m.matchedLine || m.label)}">${ctx.ico("warn")} ${ctx.escHtml(m.label)}</span>`)
              ];

              const advice = resolveCraftAdvice(it, vKey);
              const tipCls = vKey === "brick" ? "is-brick" : (vKey === "risky" ? "is-risky" : "is-safe");

              return `<div class="ws-batch-row is-${vKey}">
                <div class="ws-batch-row-main">
                  <div class="ws-batch-row-head">
                    <span class="ws-batch-row-name" title="${ctx.escHtml(dispName)}">${ctx.escHtml(dispName)}</span>
                    ${tierHtml}
                    ${rarHtml}
                    <span class="ws-batch-verdict pill ${vPillCls} pill-xs">${vLabel}</span>
                  </div>
                  ${(statChips.length || modChips.length) ? `<div class="ws-batch-chips">${statChips.join("")}${modChips.join("")}</div>` : ""}
                  <div class="ws-craft-tip ${tipCls}" title="${ctx.escHtml(advice.reason || advice.tag)}">
                    <span class="ws-craft-tip-tag">${ctx.escHtml(advice.tag)}</span>${advice.reason ? `<span class="ws-craft-tip-reason"> — ${ctx.escHtml(advice.reason)}</span>` : ""}
                  </div>
                </div>
                <button type="button" class="btn btn-icon btn-ghost ws-batch-remove-btn" data-batch-remove="${entry.origIdx}" data-batch-row-idx="${entry.idx}" title="Remove from batch" aria-label="Remove ${ctx.escHtml(dispName)}">×</button>
              </div>`;
            }).join("")
          : `<div class="dim ws-batch-empty">${totalCnt > 0 ? `No items match the ${batchFilter.toUpperCase()} filter.` : "Paste copied Waystones or Precursor Tablets above, or click Add from Clipboard to batch-screen your map tab."}</div>`;

        batchBodyHtml = `
          <div class="ws-batch-panel">
            <div class="ws-batch-input-bar">
              <textarea id="wsBatchInput" class="ws-batch-textarea" rows="3" placeholder="Paste 1 or many copied PoE 2 Waystones / Precursor Tablets (Ctrl+C in game), or click Add from Clipboard...">${ctx.escHtml(batchInputDraft)}</textarea>
              <div class="ws-batch-actions">
                <button id="wsBatchScanBtn" type="button" class="btn btn-sm btn-brass" ${batchLoading ? "disabled" : ""}>${batchLoading ? "Scanning..." : "Scan Pasted"}</button>
                <button id="wsBatchClipBtn" type="button" class="btn btn-sm" ${batchLoading ? "disabled" : ""} title="Reads your current clipboard once when clicked (100% manual)">Add from Clipboard</button>
                <button id="wsBatchClearBtn" type="button" class="btn btn-sm btn-ghost" ${(!queuedCount && !batchInputDraft) ? "disabled" : ""}>Clear</button>
              </div>
            </div>

            ${batchError ? `<div class="omen-inline-err" style="margin-bottom:8px;"><span>${ctx.ico("warn")} ${ctx.escHtml(batchError)}</span></div>` : ""}

            <div class="ws-batch-tally" role="group" aria-label="Filter scanned waystones">
              <button type="button" class="ws-batch-tally-btn num ${batchFilter === "all" ? "active" : ""}" data-batch-filter="all">All (${totalCnt})</button>
              <button type="button" class="ws-batch-tally-btn is-safe num ${batchFilter === "safe" ? "active" : ""}" data-batch-filter="safe">SAFE (${safeCnt})</button>
              <button type="button" class="ws-batch-tally-btn is-risky num ${batchFilter === "risky" ? "active" : ""}" data-batch-filter="risky">RISKY (${riskyCnt})</button>
              <button type="button" class="ws-batch-tally-btn is-brick num ${batchFilter === "brick" ? "active" : ""}" data-batch-filter="brick">BRICK (${brickCnt})</button>
              ${avgParts.length ? `<span class="ws-batch-avg-pill pill pill-xs num">${ctx.escHtml(avgParts.join(" · "))}</span>` : ""}
            </div>

            <div class="ws-batch-regex-bar subbox">
              <div class="ws-batch-regex-hdr">
                <span class="dim" style="font-size:10.5px;font-weight:600;text-transform:uppercase;">${activeBatchRegexIsBatchOnly ? "Bricked-Only Stash Regex (This Batch)" : "Profile Stash Exclusion Regex (0 Batch Bricks)"}</span>
                <span class="pill ${batchRegChars > batchRegBudget ? "pill-red" : "pill-green"} pill-xs num">${batchRegChars}/${batchRegBudget} chars${batchRegOverflow > 0 ? ` · +${batchRegOverflow} overflow` : ""}</span>
              </div>
              <code class="ws-batch-regex-code">${ctx.escHtml(activeBatchRegexText || "(No bricked exclusions active)")}</code>
              <div class="ws-batch-regex-actions">
                <button id="wsBatchCopyRegexBtn" type="button" class="btn btn-sm btn-brass" ${!activeBatchRegexText ? "disabled" : ""}>Copy Bricked Regex</button>
                ${activeBatchPart2 ? `<button id="wsBatchCopyPart2Btn" type="button" class="btn btn-sm btn-blue" title="${ctx.escHtml(activeBatchPart2)}">Copy Part 2 (+${batchRegOverflow} overflow)</button>` : ""}
                <button id="wsBatchPinF10Btn" type="button" class="btn btn-sm btn-ghost" ${(!activeBatchRegexText || batchPinning) ? "disabled" : ""} title="Pin to F10 quick-cycle regex ring">${batchPinning ? "Pinning..." : "Pin to F10"}</button>
              </div>
            </div>

            <div class="ws-batch-list">
              ${batchLoading ? ctx.renderSkeletonRows(3, "omen-skeleton-row") : rowsHtml}
            </div>
          </div>
        `;
      }

      const tierStyle = (t, isOv) => {
        const bdr = isOv ? "2px" : "1px";
        if (t === "brick") return `border:${bdr} solid var(--crimson);background:rgba(244,63,94,0.20);color:#fecdd3;`;
        if (t === "dangerous") return `border:${bdr} solid var(--amber);background:rgba(245,158,11,0.16);color:#fde68a;`;
        if (t === "caution") return `border:${bdr} solid #475569;background:rgba(71,85,105,0.18);color:#cbd5e1;`;
        return `border:${bdr} solid var(--border);background:rgba(15,23,42,0.45);color:var(--muted);opacity:0.82;`;
      };

      root.innerHTML = `
        <div style="display:flex;align-items:center;justify-content:space-between;gap:8px;flex-wrap:wrap;margin-bottom:9px;">
          <div class="seg-group" id="wsModeGroup">
            <button type="button" class="seg-btn ${mode === "waystones" ? "active" : ""}" data-wsmode="waystones">Waystones</button>
            <button type="button" class="seg-btn ${mode === "batch" ? "active" : ""}" data-wsmode="batch">Batch Scan${queuedCount > 0 ? ` (${queuedCount})` : ""}</button>
            <button type="button" class="seg-btn ${mode === "vendors" ? "active" : ""}" data-wsmode="vendors">Vendors</button>
            <button type="button" class="seg-btn ${mode === "stash" ? "active" : ""}" data-wsmode="stash">Stash</button>
          </div>
          <div style="display:flex;align-items:center;gap:6px;flex-wrap:wrap;">
            <select id="wsPresetSel" class="pob-cfg-select" aria-label="Waystone danger preset">
              <option value="auto_pob2" ${preset === "auto_pob2" ? "selected" : ""}>Auto PoB2</option>
              <option value="strict_hc" ${preset === "strict_hc" ? "selected" : ""}>Strict HC</option>
              <option value="boss_rush" ${preset === "boss_rush" ? "selected" : ""}>Boss Rush</option>
              <option value="custom" ${preset === "custom" ? "selected" : ""}>Custom</option>
            </select>
            <div class="seg-group" id="wsBudgetGroup" title="PoE 2 search box cap is 50 chars">
              <button type="button" class="seg-btn ${budget <= 50 ? "active" : ""}" data-wsbudget="50">50 (PoE 2)</button>
              <button type="button" class="seg-btn ${budget >= 250 ? "active" : ""}" data-wsbudget="250">250</button>
            </div>
          </div>
        </div>

        ${mode === "batch" ? batchBodyHtml : `
          ${mode === "waystones" ? `
            <div class="dim" style="font-size:10.5px;margin-bottom:6px;">
              Click any mod chip to cycle <b style="color:#fecaca;">Brick</b> → <b style="color:#fde68a;">Warn</b> → <b style="color:var(--muted);">Safe</b> → <b>Auto PoB2</b> (hover for live PoB2 reason):
            </div>
            <div style="display:flex;flex-wrap:wrap;gap:5px;margin-bottom:9px;">
              ${mods.map(md => `
                <button type="button" class="ws-mod-chip" data-wsmod="${ctx.escHtml(md.id)}" data-curtier="${ctx.escHtml(md.effectiveTier)}" data-isov="${md.isOverride ? "1" : "0"}"
                  style="padding:3px 7px;border-radius:3px;font-size:10.5px;cursor:pointer;font-weight:600;${tierStyle(md.effectiveTier, md.isOverride)}"
                  title="${ctx.escHtml(md.reason)} (${md.isOverride ? "User override" : "PoB2 auto"})">
                  ${md.effectiveTier === "brick" ? `${ctx.ico("x")} ` : (md.effectiveTier === "dangerous" ? `${ctx.ico("warn")} ` : "")}${ctx.escHtml(md.label)}${md.isOverride ? " *" : ""}
                </button>
              `).join("")}
            </div>
          ` : `<div class="dim" style="font-size:11px;margin-bottom:8px;">${mode === "vendors" ? "Class-aware campaign &amp; endgame town vendor regex auto-compiled to your active PoB2 build." : "Stash highlight regex built from your selected Want mods &amp; PoE 2 negation rules."}</div>`}

          ${(mode === "waystones" || mode === "stash") && waystoneWantCatalog.length ? `
            <div style="display:flex;align-items:center;gap:5px;flex-wrap:wrap;margin-bottom:9px;">
              <span class="dim" style="font-size:10.5px;font-weight:600;">Want:</span>
              ${waystoneWantCatalog.map(w => {
                const on = wantMods.includes(w.id);
                return `<button type="button" class="btn btn-sm ws-want-chip ${on ? "btn-green" : "btn-ghost"}" data-wswant="${ctx.escHtml(w.id)}" style="padding:1px 6px;font-size:10px;">${on ? `${ctx.ico("check")} ` : "+ "}${ctx.escHtml(w.label)}</button>`;
              }).join("")}
            </div>
          ` : ""}

          <div class="subbox" style="padding:9px 11px;border-color:var(--border-brass);">
            <div style="display:flex;align-items:center;justify-content:space-between;gap:8px;margin-bottom:5px;flex-wrap:wrap;">
              <span class="dim" style="font-size:10.5px;font-weight:600;text-transform:uppercase;">Live Compiled Regex (${ctx.escHtml(mode)})</span>
              <span class="pill ${charCnt > budget ? "pill-red" : "pill-green"} pill-xs num">${charCnt} / ${budget} chars${overCnt > 0 ? ` · +${overCnt} overflow` : ""}</span>
            </div>
            <code id="wsLiveRegexText" style="display:block;padding:6px 8px;background:#090d16;border:1px solid #263042;border-radius:3px;font-size:11.5px;word-break:break-all;color:var(--gold-bright);">${ctx.escHtml(part1 || "(No active exclusions — click a mod chip above)")}</code>
            <div style="display:flex;gap:6px;flex-wrap:wrap;margin-top:8px;">
              <button id="wsCopyPart1Btn" type="button" class="btn btn-sm btn-brass" ${!part1 ? "disabled" : ""}>Copy Regex</button>
              ${part2 ? `<button id="wsCopyPart2Btn" type="button" class="btn btn-sm btn-blue" title="${ctx.escHtml(part2)}">Copy Part 2 (+${overCnt} overflow)</button>` : ""}
              <button id="wsPinF10Btn" type="button" class="btn btn-sm btn-ghost" ${!part1 ? "disabled" : ""} title="Pin this regex into your F10 quick-cycle ring">Pin to F10</button>
            </div>
          </div>
        `}

        ${Array.isArray(waystoneF10Slots) && waystoneF10Slots.length ? `
          <div class="ws-f10-pinned-list">
            <div class="dim" style="font-size:10.5px;font-weight:600;text-transform:uppercase;letter-spacing:.04em;">Pinned F10 Regex Ring (${waystoneF10Slots.length})</div>
            ${waystoneF10Slots.map((sl, si) => `
              <div class="ws-f10-pill">
                <div style="min-width:0;flex:1;">
                  <div style="display:flex;align-items:center;gap:5px;">
                    <b style="color:var(--gold-bright);">${ctx.escHtml(sl.name || `Slot ${si + 1}`)}</b>
                    ${sl.mode ? `<span class="pill pill-xs">${ctx.escHtml(sl.mode)}</span>` : ""}
                  </div>
                  <code class="dim" style="display:block;font-size:10.5px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;" title="${ctx.escHtml(sl.text || "")}">${ctx.escHtml(sl.text || "")}</code>
                </div>
                <div style="display:flex;gap:4px;align-items:center;flex-shrink:0;">
                  <button type="button" class="btn btn-sm btn-ghost ws-f10-copy-btn" data-f10-idx="${si}" style="padding:1px 6px;font-size:10px;">Copy</button>
                  <button type="button" class="btn btn-icon btn-ghost ws-f10-unpin-btn" data-f10-idx="${si}" style="width:22px;height:22px;font-size:13px;color:var(--crimson-bright);" title="Unpin from F10 ring" aria-label="Unpin ${ctx.escHtml(sl.name || `Slot ${si + 1}`)}">×</button>
                </div>
              </div>
            `).join("")}
          </div>
        ` : ""}
      `;

      root.querySelectorAll("[data-wsmode]").forEach(b => {
        b.onclick = () => {
          waystoneBuilderMode = b.dataset.wsmode || "waystones";
          waystoneBuilderCustomRegex = null;
          renderWaystoneRegexBuilder();
          if (waystoneBuilderMode !== "batch") {
            refreshCompiledModeRegex(waystoneBuilderMode, budget);
          }
        };
      });
      const pSel = document.getElementById("wsPresetSel");
      if (pSel) pSel.onchange = () => saveWaystoneProfile({ preset: pSel.value }, `Waystone preset → ${pSel.options[pSel.selectedIndex].text}`);

      if (mode === "batch") {
        const batchTa = document.getElementById("wsBatchInput");
        const clearBtn = document.getElementById("wsBatchClearBtn");
        if (batchTa) {
          batchTa.oninput = () => {
            batchInputDraft = batchTa.value;
            if (clearBtn) clearBtn.disabled = !queuedCount && !batchInputDraft.trim();
          };
        }
        const scanBtn = document.getElementById("wsBatchScanBtn");
        if (scanBtn) {
          scanBtn.onclick = async () => {
            const rawTextVal = batchTa ? batchTa.value : batchInputDraft;
            const parsedBlocks = splitClipboardItems(rawTextVal);
            if (!parsedBlocks.length) {
              batchError = "Paste one or more copied PoE 2 Waystones or Precursor Tablets first.";
              renderWaystoneRegexBuilder();
              return;
            }
            const { next, addedCount, capReached } = mergeUniqueRawBlocks(batchRawItems, parsedBlocks);
            if (addedCount === 0 && capReached) {
              if (typeof ctx.showToast === "function") {
                ctx.showToast("Batch queue is full (60/60 max)");
              }
              return;
            }
            if (capReached && typeof ctx.showToast === "function") {
              ctx.showToast("Batch queue reached 60/60 max — extra items skipped");
            }
            batchInputDraft = "";
            await evaluateBatchItems(next, true);
          };
        }
        const clipBtn = document.getElementById("wsBatchClipBtn");
        if (clipBtn) clipBtn.onclick = () => handleBatchAddFromClipboard();
        if (clearBtn) {
          clearBtn.onclick = () => {
            batchRawItems = [];
            batchResult = null;
            batchFilter = "all";
            batchInputDraft = "";
            batchError = "";
            renderWaystoneRegexBuilder();
          };
        }
        root.querySelectorAll("[data-batch-filter]").forEach(btn => {
          btn.onclick = () => {
            batchFilter = btn.dataset.batchFilter || "all";
            renderWaystoneRegexBuilder();
          };
        });
        const copyBatchRegBtn = document.getElementById("wsBatchCopyRegexBtn");
        if (copyBatchRegBtn) {
          copyBatchRegBtn.onclick = () => {
            if (!activeBatchRegexText) return;
            const lbl = activeBatchRegexIsBatchOnly ? "Bricked-only stash regex" : "Profile exclusion regex";
            ctx.copyText(activeBatchRegexText, `Copied ${lbl} (${activeBatchRegexText.length} chars)`);
          };
        }
        const copyBatchPart2Btn = document.getElementById("wsBatchCopyPart2Btn");
        if (copyBatchPart2Btn) {
          copyBatchPart2Btn.onclick = () => {
            if (!activeBatchPart2) return;
            ctx.copyText(activeBatchPart2, `Copied Part 2 overflow regex (${activeBatchPart2.length} chars)`);
          };
        }
        const pinBatchF10Btn = document.getElementById("wsBatchPinF10Btn");
        if (pinBatchF10Btn) {
          pinBatchF10Btn.onclick = () => handlePinBatchRegex(activeBatchRegexText, activeBatchRegexIsBatchOnly);
        }
        root.querySelectorAll(".ws-batch-remove-btn").forEach(btn => {
          btn.onclick = async () => {
            const origIdx = Number(btn.dataset.batchRemove);
            const rowIdx = Number(btn.dataset.batchRowIdx);
            const rowObj = (Number.isInteger(rowIdx) && rawBatchItemsList[rowIdx]) ? rawBatchItemsList[rowIdx] : null;
            let removeAt = -1;
            if (rowObj && typeof rowObj.rawText === "string" && rowObj.rawText.trim()) {
              const targetNorm = normalizeClipboardBlock(rowObj.rawText);
              removeAt = batchRawItems.findIndex(r => normalizeClipboardBlock(r) === targetNorm);
            }
            if (removeAt < 0) {
              removeAt = (Number.isInteger(origIdx) && origIdx >= 0 && origIdx < batchRawItems.length)
                ? origIdx
                : ((Number.isInteger(rowIdx) && rowIdx >= 0 && rowIdx < batchRawItems.length) ? rowIdx : -1);
            }
            if (removeAt < 0) return;
            const nextRaw = batchRawItems.filter((_, i) => i !== removeAt);
            if (!nextRaw.length) {
              batchRawItems = [];
              batchResult = null;
              batchFilter = "all";
              batchError = "";
              renderWaystoneRegexBuilder();
            } else {
              await evaluateBatchItems(nextRaw, false);
            }
          };
        });
      }
      root.querySelectorAll("[data-wsbudget]").forEach(b => {
        b.onclick = () => saveWaystoneProfile({ regexBudget: Number(b.dataset.wsbudget) || 50 }, `Regex budget → ${b.dataset.wsbudget} chars`);
      });
      root.querySelectorAll(".ws-mod-chip").forEach(chip => {
        chip.onclick = () => {
          const modId = chip.dataset.wsmod;
          const curOv = overrides[modId];
          const nextOv = { ...overrides };
          // Cycle: auto (unset) -> brick -> warn -> safe -> auto
          if (!curOv) nextOv[modId] = "brick";
          else if (curOv === "brick") nextOv[modId] = "warn";
          else if (curOv === "warn" || curOv === "dangerous") nextOv[modId] = "safe";
          else delete nextOv[modId];
          saveWaystoneProfile({ overrides: nextOv });
        };
      });
      root.querySelectorAll(".ws-want-chip").forEach(chip => {
        chip.onclick = () => {
          const wid = chip.dataset.wswant;
          const nextWants = wantMods.includes(wid) ? wantMods.filter(x => x !== wid) : [...wantMods, wid];
          saveWaystoneProfile({ wantMods: nextWants });
        };
      });
      const cp1 = document.getElementById("wsCopyPart1Btn");
      if (cp1) cp1.onclick = () => ctx.copyText(part1, `Copied ${mode} regex (${charCnt}/${budget} chars)!`);
      const cp2 = document.getElementById("wsCopyPart2Btn");
      if (cp2) cp2.onclick = () => ctx.copyText(part2, "Copied Part 2 overflow regex!");
      const pinBtn = document.getElementById("wsPinF10Btn");
      if (pinBtn) {
        pinBtn.onclick = () => {
          const slotName = `Pinned ${mode.charAt(0).toUpperCase() + mode.slice(1)}`;
          const existing = (waystoneF10Slots || []).filter(s => s && s.text !== part1).slice(0, 5);
          saveWaystoneProfile({ f10RegexSlots: [...existing, { name: slotName, mode, text: part1 }] }, `Pinned "${slotName}" to F10 ring!`);
        };
      }
      root.querySelectorAll(".ws-f10-copy-btn").forEach(btn => {
        btn.onclick = () => {
          const sl = waystoneF10Slots[Number(btn.dataset.f10Idx)];
          if (sl && sl.text) ctx.copyText(sl.text, `Copied ${sl.name || "Pinned F10 Regex"}!`);
        };
      });
      root.querySelectorAll(".ws-f10-unpin-btn").forEach(btn => {
        btn.onclick = async () => {
          const removeIndex = Number(btn.dataset.f10Idx);
          if (!Number.isInteger(removeIndex) || removeIndex < 0 || removeIndex >= waystoneF10Slots.length) return;
          const removed = waystoneF10Slots[removeIndex];
          let handled = false;
          if (ctx.isLocalBridge) {
            try {
              const resp = await ctx.apiFetch("/api/waystone/f10-pin", {
                method: "POST",
                headers: { "Content-Type": "application/json" },
                body: JSON.stringify({ removeIndex })
              });
              if (resp.ok) {
                const data = await resp.json().catch(() => null);
                if (data && data.ok) {
                  waystoneF10Slots = Array.isArray(data.f10RegexSlots)
                    ? data.f10RegexSlots
                    : waystoneF10Slots.filter((_, idx) => idx !== removeIndex);
                  handled = true;
                  renderWaystoneRegexBuilder();
                  ctx.showToast(`Unpinned "${(removed && removed.name) || "slot"}" from F10 ring`);
                }
              }
            } catch (_) {}
          }
          if (!handled) {
            const next = waystoneF10Slots.filter((_, idx) => idx !== removeIndex);
            saveWaystoneProfile({ f10RegexSlots: next }, `Unpinned "${(removed && removed.name) || "slot"}" from F10 ring`);
          }
        };
      });
    }

    return {
      fetchWaystoneProfile,
      saveWaystoneProfile,
      refreshCompiledModeRegex,
      renderWaystoneRegexBuilder,
      getProfile: () => (waystoneProfileData && waystoneProfileData.profile ? waystoneProfileData.profile : null),
      getProfileData: () => waystoneProfileData,
      getVendorRegexPart1: () => (waystoneProfileData && waystoneProfileData.profile && waystoneProfileData.profile.vendorRegex && waystoneProfileData.profile.vendorRegex.part1) || ""
    };
  };
})();
