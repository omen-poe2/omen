/* ==========================================================================
   Omen — Live Economy Popover, League Switcher & Tools Ticker
   ========================================================================== */
(() => {
  "use strict";
  window.OmenModules = window.OmenModules || {};

  window.OmenModules.createToolsEconomy = function createToolsEconomy(ctx) {
    let availableLeagues = [];
    let selectedLeagueOverride = "";
    let economyPopoverOpen = false;
    let economyActiveCat = "currency";
    let economyRatesCache = {};
    let economyRatesLoading = false;
    let economyError = "";
    let quickConvAmount = "1";
    let quickConvUnit = "div"; // "div" | "chaos" | "ex"

    function getCurrentRatesFromData(data) {
      const divEx = Number(
        (data && data.divinePrice) ||
        (economyRatesCache.currency && economyRatesCache.currency.divinePrice) ||
        ctx.liveDivinePrice ||
        300
      );
      const chaosPerDiv = Number(
        (data && data.chaosPerDiv) ||
        (economyRatesCache.currency && economyRatesCache.currency.chaosPerDiv) ||
        20
      );
      const safeDivEx = Number.isFinite(divEx) && divEx > 0.5 ? divEx : 300;
      const safeCpd = Number.isFinite(chaosPerDiv) && chaosPerDiv > 0.5 ? chaosPerDiv : 20;
      return { divEx: safeDivEx, chaosPerDiv: safeCpd, exPerChaos: safeDivEx / safeCpd };
    }

    function convertQuickAmount(amount, fromUnit, divEx, chaosPerDiv) {
      if (typeof window !== "undefined" && window.OmenLensHelpers && typeof window.OmenLensHelpers.convertCurrencyAmount === "function") {
        return window.OmenLensHelpers.convertCurrencyAmount(amount, fromUnit, divEx, chaosPerDiv);
      }
      const d = Number(divEx) > 0.5 ? Number(divEx) : 300;
      const c = Number(chaosPerDiv) > 0.5 ? Number(chaosPerDiv) : 20;
      const epc = d / c;
      const amt = Number(amount);
      if (!Number.isFinite(amt) || amt <= 0) {
        return { div: 0, chaos: 0, ex: 0, divEx: d, chaosPerDiv: c, exPerChaos: Math.round(epc * 100) / 100 };
      }
      const u = String(fromUnit || "div").toLowerCase();
      const exVal = u === "chaos" ? amt * epc : (u === "ex" ? amt : amt * d);
      return {
        div: Math.round((exVal / d) * 10000) / 10000,
        chaos: Math.round((exVal / epc) * 100) / 100,
        ex: Math.round(exVal * 100) / 100,
        divEx: d,
        chaosPerDiv: c,
        exPerChaos: Math.round(epc * 100) / 100
      };
    }

    function fmtConvNum(val, maxDec = 2) {
      const n = Number(val);
      if (!Number.isFinite(n)) return "0";
      if (Math.abs(n) >= 100) return Math.round(n).toLocaleString("en-US");
      return n.toFixed(maxDec).replace(/\.0+$/, "").replace(/(\.\d*[1-9])0+$/, "$1");
    }

    function buildEconomyTradeUrl(it, league) {
      if (it && it.tradeUrl) return String(it.tradeUrl);
      const lg = String(league || "Standard").trim() || "Standard";
      const term = String((it && it.name) || "").trim();
      if (!term) return `https://www.pathofexile.com/trade2/search/poe2/${encodeURIComponent(lg)}`;
      const q = { query: { status: { option: "online" }, type: term }, sort: { price: "asc" } };
      return `https://www.pathofexile.com/trade2/search/poe2/${encodeURIComponent(lg)}?q=${encodeURIComponent(JSON.stringify(q))}`;
    }

    function openLensFromPopover(subView) {
      openEconomyPopover(false);
      if (typeof ctx.openToolsDrawer === "function") {
        ctx.openToolsDrawer(true, "lens");
      }
      if (ctx.lensMod && typeof ctx.lensMod.openSubView === "function") {
        ctx.lensMod.openSubView(subView || "cheatsheet");
      }
    }

    function updateQuickConverterReadout(data) {
      const outEl = document.getElementById("econQuickConvOut");
      const ratioTag = document.getElementById("econQuickConvRatio");
      const rates = getCurrentRatesFromData(data);
      if (ratioTag) {
        ratioTag.textContent = `1 Div = ${fmtConvNum(rates.chaosPerDiv, 1)} C = ${Math.round(rates.divEx)} Ex`;
      }
      if (!outEl) return;
      const conv = convertQuickAmount(quickConvAmount, quickConvUnit, rates.divEx, rates.chaosPerDiv);
      outEl.innerHTML = `<span class="econ-qconv-chip ${quickConvUnit === "div" ? "is-src" : ""}">${fmtConvNum(conv.div, conv.div >= 10 ? 2 : 3)} Div</span>`
        + `<span class="dim">=</span>`
        + `<span class="econ-qconv-chip is-cyan ${quickConvUnit === "chaos" ? "is-src" : ""}">${fmtConvNum(conv.chaos, 1)} Chaos</span>`
        + `<span class="dim">=</span>`
        + `<span class="econ-qconv-chip ${quickConvUnit === "ex" ? "is-src" : ""}">${fmtConvNum(conv.ex, 1)} Ex</span>`;
    }

    function ensureEconomyPopoverChrome(data) {
      const pop = document.getElementById("economyPopover");
      const listEl = document.getElementById("econRatesList");
      if (!pop || !listEl || typeof document.createElement !== "function") return;

      let convBox = document.getElementById("econQuickConverter");
      if (!convBox && typeof pop.insertBefore === "function") {
        convBox = document.createElement("div");
        convBox.id = "econQuickConverter";
        convBox.className = "econ-quick-conv";
        convBox.innerHTML = `
          <div class="econ-qconv-row">
            <input id="econQuickConvInput" class="econ-qconv-input num" type="number" min="0" step="any" value="${ctx.escHtml(quickConvAmount)}" aria-label="Quick currency converter amount" />
            <div class="seg-group econ-qconv-units" role="tablist" aria-label="Currency unit">
              <button type="button" class="seg-btn ${quickConvUnit === "div" ? "active" : ""}" data-qconv-unit="div">Div</button>
              <button type="button" class="seg-btn ${quickConvUnit === "chaos" ? "active" : ""}" data-qconv-unit="chaos">Chaos</button>
              <button type="button" class="seg-btn ${quickConvUnit === "ex" ? "active" : ""}" data-qconv-unit="ex">Ex</button>
            </div>
            <span id="econQuickConvRatio" class="econ-qconv-ratio dim num"></span>
          </div>
          <div id="econQuickConvOut" class="econ-qconv-out num"></div>
        `;
        pop.insertBefore(convBox, listEl);

        const inp = document.getElementById("econQuickConvInput");
        if (inp) {
          inp.oninput = () => {
            quickConvAmount = inp.value;
            updateQuickConverterReadout(economyRatesCache[economyActiveCat] || null);
          };
        }
        convBox.querySelectorAll("[data-qconv-unit]").forEach((b) => {
          b.onclick = () => {
            quickConvUnit = b.dataset.qconvUnit || "div";
            convBox.querySelectorAll("[data-qconv-unit]").forEach((x) => {
              x.classList.toggle("active", x.dataset.qconvUnit === quickConvUnit);
            });
            updateQuickConverterReadout(economyRatesCache[economyActiveCat] || null);
          };
        });
      }
      updateQuickConverterReadout(data);

      let footer = document.getElementById("econLensFooter");
      if (!footer && typeof pop.appendChild === "function") {
        footer = document.createElement("div");
        footer.id = "econLensFooter";
        footer.className = "econ-lens-footer";
        footer.innerHTML = `
          <button id="econOpenCheatSheetBtn" type="button" class="btn btn-sm btn-brass" style="flex:1;justify-content:center;" title="Open full Currency Exchange Calculator &amp; 12-Mechanic Value Cheat-Sheets">${ctx.ico("spark")} Stash Lens &amp; Mechanic Cheat-Sheets</button>
          <button id="econOpenScannerBtn" type="button" class="btn btn-sm btn-ghost" title="Paste a PoE 2 Stash, Inventory, or Ritual screenshot for instant price pills">${ctx.ico("camera")} Scan</button>
        `;
        pop.appendChild(footer);
        const cheatBtn = document.getElementById("econOpenCheatSheetBtn");
        if (cheatBtn) cheatBtn.onclick = () => openLensFromPopover("cheatsheet");
        const scanBtn = document.getElementById("econOpenScannerBtn");
        if (scanBtn) scanBtn.onclick = () => openLensFromPopover("scanner");
      }
    }

    function renderLeagueOverrideSelect() {
      const sel = document.getElementById("leagueOverrideSelect");
      if (!sel) return;
      const activeLg = selectedLeagueOverride || "";
      const list = Array.isArray(availableLeagues) ? availableLeagues : [];
      const seen = new Set();
      const opts = [`<option value="" ${!activeLg ? "selected" : ""}>Auto-detect League</option>`];
      for (const item of list) {
        const id = typeof item === "string" ? item : (item && (item.id || item.name || item.league || ""));
        const label = typeof item === "string" ? item : (item && (item.label || item.name || item.id || ""));
        if (!id || seen.has(id)) continue;
        seen.add(id);
        opts.push(`<option value="${ctx.escHtml(id)}" ${activeLg === id ? "selected" : ""}>${ctx.escHtml(label || id)}</option>`);
      }
      if (activeLg && !seen.has(activeLg)) {
        opts.push(`<option value="${ctx.escHtml(activeLg)}" selected>${ctx.escHtml(activeLg)}</option>`);
      }
      sel.innerHTML = opts.join("");
      sel.value = activeLg;
    }

    async function fetchLeaguesList() {
      if (!ctx.isLocalBridge) return;
      try {
        const resp = await ctx.apiFetch("/api/leagues", { cache: "no-store" });
        if (!resp.ok) return;
        const res = await resp.json().catch(() => null);
        if (res) {
          if (Array.isArray(res.leagues)) availableLeagues = res.leagues;
          else if (Array.isArray(res)) availableLeagues = res;
          if (!Array.isArray(res)) {
            selectedLeagueOverride = typeof res.leagueOverride === "string"
              ? res.leagueOverride
              : (typeof res.override === "string" ? res.override : "");
          }
          renderLeagueOverrideSelect();
        }
      } catch (_) {}
    }

    async function switchLeagueOverride(leagueVal) {
      if (!ctx.isLocalBridge) return;
      const nextLg = String(leagueVal || "").trim();
      selectedLeagueOverride = nextLg;
      try {
        const res = await (await ctx.apiFetch("/api/league", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ league: nextLg })
        })).json();
        if (res && res.ok !== false) {
          if (typeof res.leagueOverride === "string") selectedLeagueOverride = res.leagueOverride;
          if (res.divinePrice > 0) ctx.liveDivinePrice = Number(res.divinePrice);
          const lp = document.getElementById("leaguePill");
          if (lp && (res.league || ctx.liveDivinePrice)) {
            lp.style.display = "inline-flex";
            lp.innerHTML = `${(window.ARC_ICONS && window.ARC_ICONS.coin) || ""}<span>1 Div = ${Math.round(res.divinePrice || ctx.liveDivinePrice || 300)} Ex</span>`;
          }
          economyRatesCache = {};
          ctx.invalidatePobCaches();
          renderLeagueOverrideSelect();
          await fetchEconomyRates(economyActiveCat, true);
          if (ctx.state.activeTab === "gear") ctx.renderUpgradeAdvisor(ctx.computeGearSummary());
          if (ctx.state.activeTab === "overview") ctx.renderOverview();
          ctx.showToast(`League switched → ${res.league || nextLg || "Auto-detect"} (rates & Trade 2 links updated)`);
        } else {
          ctx.showToast((res && res.error) || "Could not switch league");
        }
      } catch (e) {
        ctx.showToast(`League switch failed: ${e}`);
      }
    }

    function openEconomyPopover(open) {
      economyPopoverOpen = !!open;
      const pop = document.getElementById("economyPopover");
      const btn = document.getElementById("leaguePill");
      if (pop) pop.style.display = economyPopoverOpen ? "flex" : "none";
      if (btn) btn.setAttribute("aria-expanded", String(economyPopoverOpen));
      if (economyPopoverOpen) {
        if (ctx.syncCenterOpen) ctx.openSyncCenter(false);
        if (ctx.toolsDrawerOpen) ctx.openToolsDrawer(false);
        if (ctx.pobConfigOpen) { ctx.pobConfigOpen = false; ctx.renderPobConfigBar(); }
        renderLeagueOverrideSelect();
        fetchLeaguesList();
        renderEconomyPopover();
        fetchEconomyRates(economyActiveCat, false);
      }
    }

    async function fetchEconomyRates(category = "currency", force = false) {
      const cat = category || "currency";
      if (!ctx.isLocalBridge) {
        economyRatesLoading = false;
        economyError = "Local Omen bridge offline — unable to fetch live economy rates.";
        renderEconomyPopover();
        renderDiagEconomyTicker();
        return;
      }
      if (!force && economyRatesCache[cat] && (Date.now() - economyRatesCache[cat]._fetchedAt) < 120000) {
        economyError = "";
        renderEconomyPopover();
        renderDiagEconomyTicker();
        return;
      }
      economyRatesLoading = true;
      economyError = "";
      renderEconomyPopover();
      renderDiagEconomyTicker();
      try {
        const res = await (await ctx.apiFetch(`/api/economy/rates?category=${encodeURIComponent(cat)}${force ? "&force=1" : ""}`, { cache: "no-store" })).json();
        if (res && res.ok) {
          res._fetchedAt = res.stale ? (Date.now() - 105000) : Date.now();
          economyRatesCache[cat] = res;
          economyError = "";
          if (res.divinePrice > 0) {
            ctx.liveDivinePrice = Number(res.divinePrice);
            const lp = document.getElementById("leaguePill");
            if (lp) {
              lp.style.display = "inline-flex";
              lp.innerHTML = `${(window.ARC_ICONS && window.ARC_ICONS.coin) || ""}<span>1 Div = ${Math.round(ctx.liveDivinePrice)} Ex</span>`;
            }
          }
        } else {
          economyError = (res && res.error) || "Live exchange rates temporarily unavailable.";
        }
      } catch (e) {
        economyError = `Could not reach live economy service (${e && e.message ? e.message : "offline"}).`;
      } finally {
        economyRatesLoading = false;
        renderEconomyPopover();
        renderDiagEconomyTicker();
      }
    }

    function renderEconomyStaleBanner(data) {
      if (!data || !data.stale) return "";
      const detail = data.error ? ` (${data.error})` : "";
      return `<div class="subbox" style="padding:6px 8px;margin-bottom:6px;border-color:rgba(214,158,69,0.45);background:rgba(214,158,69,0.08);display:flex;align-items:center;justify-content:space-between;gap:8px;font-size:10.5px;color:#e8cfa0;">
        <span>${ctx.ico("warn")} Offline fallback rates — live economy sources unavailable${ctx.escHtml(detail)}.</span>
        <button type="button" class="btn btn-sm btn-ghost econ-retry-btn" style="flex-shrink:0;">Retry</button>
      </div>`;
    }

    function renderEconomyItemsHtml(data) {
      if (!data || !Array.isArray(data.items) || !data.items.length) {
        if (economyRatesLoading) {
          return ctx.renderSkeletonRows(6, "omen-skeleton-row");
        }
        if (economyError) {
          return `<div class="omen-inline-err">
            <span>${ctx.ico("warn")} ${ctx.escHtml(economyError)}</span>
            <button type="button" class="btn btn-sm econ-retry-btn">Retry</button>
          </div>`;
        }
        return `<div class="omen-empty-state"><span>No live rates loaded yet for this category.</span><button type="button" class="btn btn-sm econ-retry-btn">${ctx.ico("refresh")} Load Rates</button></div>`;
      }
      const icons = window.ICONS || window.ARC_ICONS || {};
      const activeLg = (data && data.league) || "Standard";
      return data.items.slice(0, 24).map(it => {
        const chg = typeof it.change7dPct === "number" && Number.isFinite(it.change7dPct) ? it.change7dPct : null;
        const isUp = chg == null ? true : chg >= 0;
        const spk = icons.sparklineSvg ? icons.sparklineSvg(it.sparkline7d || [], isUp, 66, 20) : "";
        const pxEx = Number(it.unitEx || 0);
        const pxDiv = Number(it.unitDiv || 0);
        const pxCh = Number(it.unitChaos || 0);
        const priceLabel = pxDiv >= 0.8 ? `${pxDiv.toFixed(2)} Div` : `${pxEx.toFixed(pxEx >= 10 ? 1 : 2)} Ex`;
        const subLabel = pxDiv >= 0.8 ? `${pxEx.toFixed(0)} Ex` : (pxCh >= 0.1 ? `${pxCh.toFixed(1)} C` : "");
        const tradeUrl = buildEconomyTradeUrl(it, activeLg);
        return `<div class="econ-rate-row">
          <div style="min-width:0;flex:1;">
            <div style="font-size:11.5px;font-weight:600;color:var(--text);white-space:nowrap;overflow:hidden;text-overflow:ellipsis;">${ctx.escHtml(it.name)}</div>
            <div class="dim num" style="font-size:10px;">${ctx.escHtml(it.source || "poe2scout")}${it.volume ? ` · Vol ${it.volume}` : ""}</div>
          </div>
          <div style="flex-shrink:0;">${spk}</div>
          <div style="text-align:right;min-width:72px;" class="num">
            <div style="font-size:11.5px;font-weight:700;color:var(--gold-bright);">${ctx.escHtml(priceLabel)}</div>
            <div style="font-size:10px;display:flex;justify-content:flex-end;gap:4px;align-items:center;">
              ${subLabel ? `<span class="dim">${ctx.escHtml(subLabel)}</span>` : ""}
              ${chg != null ? `<span class="${isUp ? "econ-delta-pos" : "econ-delta-neg"}">${chg >= 0 ? "+" : ""}${chg.toFixed(1)}%</span>` : ""}
            </div>
          </div>
          <button type="button" class="btn btn-icon btn-ghost econ-trade-btn" data-trade-url="${ctx.escHtml(tradeUrl)}" title="Search ${ctx.escHtml(it.name)} on PoE 2 Trade 2" aria-label="Search ${ctx.escHtml(it.name)} on Trade 2">${ctx.ico("trade")}</button>
        </div>`;
      }).join("");
    }

    function renderEconomyPopover() {
      const listEl = document.getElementById("econRatesList");
      const ratioEl = document.getElementById("econRatioStrip");
      const tabsEl = document.getElementById("econCategoryTabs");
      if (tabsEl) {
        tabsEl.querySelectorAll("[data-econ-cat]").forEach(b => {
          b.classList.toggle("active", b.dataset.econCat === economyActiveCat);
        });
      }
      const data = economyRatesCache[economyActiveCat] || null;
      ensureEconomyPopoverChrome(data);
      if (ratioEl) {
        if (data) {
          const divEx = Math.round(Number(data.divinePrice || ctx.liveDivinePrice || 300));
          const cpd = Math.round(Number(data.chaosPerDiv || 20));
          const staleNote = data.stale ? " · Offline Fallback" : "";
          ratioEl.textContent = `${data.league || "PoE 2"} · 1 Div = ${divEx} Ex = ${cpd} Chaos${data.updatedAt ? ` · ${ctx.shortTime(data.updatedAt)}` : ""}${staleNote}`;
        } else {
          ratioEl.textContent = `1 Div = ${Math.round(ctx.liveDivinePrice || 300)} Ex · Loading rates…`;
        }
      }
      if (listEl) {
        listEl.innerHTML = `${renderEconomyStaleBanner(data)}<div style="display:flex;flex-direction:column;gap:5px;">${renderEconomyItemsHtml(data)}</div>`;
        listEl.querySelectorAll(".econ-retry-btn").forEach(b => { b.onclick = () => fetchEconomyRates(economyActiveCat, true); });
        listEl.querySelectorAll(".econ-trade-btn").forEach(b => {
          b.onclick = (ev) => {
            if (ev && typeof ev.stopPropagation === "function") ev.stopPropagation();
            const u = b.dataset.tradeUrl;
            if (u && typeof ctx.openExternalUrl === "function") ctx.openExternalUrl(u);
          };
        });
      }
    }

    function renderDiagEconomyTicker() {
      const root = document.getElementById("diagEconomyRoot");
      const badge = document.getElementById("diagEconBadge");
      if (badge && ctx.liveDivinePrice) badge.textContent = `1 Div = ${Math.round(ctx.liveDivinePrice)} Ex`;
      if (!root) return;
      const data = economyRatesCache[economyActiveCat] || null;
      root.innerHTML = `
        <div style="display:flex;align-items:center;justify-content:space-between;gap:8px;flex-wrap:wrap;margin-bottom:8px;">
          <div class="seg-group" id="diagEconTabs" style="flex-wrap:wrap;">
            <button type="button" class="seg-btn ${economyActiveCat === "currency" ? "active" : ""}" data-decat="currency">Currency</button>
            <button type="button" class="seg-btn ${economyActiveCat === "runes" ? "active" : ""}" data-decat="runes">Runes</button>
            <button type="button" class="seg-btn ${economyActiveCat === "soul_cores" ? "active" : ""}" data-decat="soul_cores">Soul Cores</button>
            <button type="button" class="seg-btn ${economyActiveCat === "omens" ? "active" : ""}" data-decat="omens">Omens</button>
            <button type="button" class="seg-btn ${economyActiveCat === "essences" ? "active" : ""}" data-decat="essences">Essences</button>
            <button type="button" class="seg-btn ${economyActiveCat === "fragments" ? "active" : ""}" data-decat="fragments">Fragments</button>
          </div>
          <button id="diagEconRefBtn" type="button" class="btn btn-sm btn-ghost">${ctx.ico("refresh")} Refresh</button>
        </div>
        ${renderEconomyStaleBanner(data)}
        <div style="display:grid;grid-template-columns:repeat(auto-fill,minmax(260px,1fr));gap:6px;max-height:260px;overflow-y:auto;">${renderEconomyItemsHtml(data)}</div>
      `;
      root.querySelectorAll("[data-decat]").forEach(b => {
        b.onclick = () => {
          economyActiveCat = b.dataset.decat;
          fetchEconomyRates(economyActiveCat, false);
        };
      });
      const rb = document.getElementById("diagEconRefBtn");
      if (rb) rb.onclick = () => fetchEconomyRates(economyActiveCat, true);
      root.querySelectorAll(".econ-retry-btn").forEach(b => { b.onclick = () => fetchEconomyRates(economyActiveCat, true); });
      root.querySelectorAll(".econ-trade-btn").forEach(b => {
        b.onclick = (ev) => {
          if (ev && typeof ev.stopPropagation === "function") ev.stopPropagation();
          const u = b.dataset.tradeUrl;
          if (u && typeof ctx.openExternalUrl === "function") ctx.openExternalUrl(u);
        };
      });
    }

    return {
      renderLeagueOverrideSelect,
      fetchLeaguesList,
      switchLeagueOverride,
      openEconomyPopover,
      fetchEconomyRates,
      renderEconomyItemsHtml,
      renderEconomyPopover,
      renderDiagEconomyTicker,
      convertQuickAmount,
      openLensFromPopover,
      isOpen: () => economyPopoverOpen,
      getActiveCat: () => economyActiveCat,
      setActiveCat: (cat) => { economyActiveCat = cat || "currency"; }
    };
  };
})();
