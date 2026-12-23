/* ==========================================================================
   Omen — Zero-Scrape Map-Run Profit & ROI Ledger
   ========================================================================== */
(() => {
  "use strict";
  window.OmenModules = window.OmenModules || {};

  window.OmenModules.createToolsRoi = function createToolsRoi(ctx) {
    let roiSessionData = null;
    let roiDefaultMapCostEx = 2;
    let roiLoading = false;
    let roiError = "";
    let dumpStageActive = false;

    async function fetchRoiSession() {
      if (!ctx.isLocalBridge) {
        roiLoading = false;
        roiError = "Local Omen bridge offline — start the desktop app to track session map ROI.";
        renderRoiLedger();
        return;
      }
      roiLoading = true;
      roiError = "";
      renderRoiLedger();
      try {
        const res = await (await ctx.apiFetch("/api/roi/session", { cache: "no-store" })).json();
        if (res && res.ok) {
          roiSessionData = res;
          roiError = "";
          if (typeof res.defaultMapCostEx === "number") roiDefaultMapCostEx = res.defaultMapCostEx;
          if (ctx.state.activeTab === "overview") ctx.renderOverview();
        } else {
          roiError = (res && res.error) || "Could not load session ROI ledger.";
        }
      } catch (e) {
        roiError = `Could not reach ROI ledger service (${e && e.message ? e.message : "offline"}).`;
      } finally {
        roiLoading = false;
        renderRoiLedger();
      }
    }

    async function logQuickDrop(itemName, qty = 1) {
      if (!ctx.isLocalBridge) return;
      try {
        const res = await (await ctx.apiFetch("/api/roi/log-drop", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ itemName, qty, source: "quick_chip" })
        })).json();
        if (res && res.ok && res.summary) {
          roiSessionData = { ...res.summary, ok: true, defaultMapCostEx: roiDefaultMapCostEx };
          renderRoiLedger();
          if (ctx.state.activeTab === "overview") ctx.renderOverview();
          ctx.showToast(`Logged +${qty} ${itemName} (+${Number((res.drop && res.drop.totalEx) || 0).toFixed(1)} Ex)!`);
        }
      } catch (_) {}
    }

    async function stageClipboardStackForRoi(raw) {
      if (!ctx.isLocalBridge || !raw) return;
      const item = ctx.parsePoE2Item(raw);
      if (!item || !item.name) return;
      const sm = raw.match(/^Stack Size:\s*([\d,]+)/im);
      const qty = sm ? Math.max(1, Number(String(sm[1]).replace(/,/g, "")) || 1) : 1;
      const key = `${item.name.toLowerCase()}|${qty}|${raw.length}`;
      try {
        const res = await (await ctx.apiFetch("/api/roi/dump-stage", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ action: "add", key, itemName: item.name, qty })
        })).json();
        if (res && res.ok && res.summary) {
          roiSessionData = { ...res.summary, ok: true, defaultMapCostEx: roiDefaultMapCostEx };
          renderRoiLedger();
          ctx.showToast(res.added ? `Staged ${qty}× ${item.name} in Dump Tally` : `Already staged: ${qty}× ${item.name}`);
        }
      } catch (_) {}
    }

    function renderRoiLedger() {
      const root = document.getElementById("roiLedgerRoot");
      if (!root) return;
      const d = roiSessionData;
      if (!d) {
        if (roiError) {
          root.innerHTML = `<div class="omen-inline-err">
            <span>${ctx.ico("warn")} ${ctx.escHtml(roiError)}</span>
            <button id="roiRetryBtn" type="button" class="btn btn-sm">Retry</button>
          </div>`;
          const rb = document.getElementById("roiRetryBtn");
          if (rb) rb.onclick = () => fetchRoiSession();
        } else if (roiLoading) {
          root.innerHTML = ctx.renderSkeletonRows(3, "omen-skeleton-row");
        } else {
          root.innerHTML = `<div class="omen-empty-state"><span>No session ROI data loaded yet.</span><button id="roiRetryBtn" type="button" class="btn btn-sm">Load Session</button></div>`;
          const rb = document.getElementById("roiRetryBtn");
          if (rb) rb.onclick = () => fetchRoiSession();
        }
        return;
      }
      const netEx = Number(d.netProfitEx || 0);
      const netDiv = Number(d.netProfitDiv || 0);
      const exHr = Number(d.exPerHour || 0);
      const divHr = Number(d.divPerHour || 0);
      const mapsHr = Number(d.mapsPerHour || 0);
      const avgClear = ctx.fmtSec(Number(d.avgClearSec || 0));
      const townPct = Math.round(Number(d.townTimePct || 0));
      const runs = Array.isArray(d.recentRuns) ? d.recentRuns : [];
      const looseDrops = Array.isArray(d.looseDrops) ? d.looseDrops : [];
      const dumpStage = Array.isArray(d.dumpStage) ? d.dumpStage : [];
      const dumpTot = Number(d.dumpStageTotalEx || 0);

      const renderDropPills = (drops) => (drops || []).map(dr => `
        <span class="roi-drop-pill">
          ${dr.qty > 1 ? `${dr.qty}× ` : ""}${ctx.escHtml(dr.itemName)} (+${Number(dr.totalEx || 0).toFixed(1)} Ex)
          <button type="button" class="roi-del-drop-btn" data-drop-id="${dr.id}" style="background:none;border:none;color:inherit;cursor:pointer;padding:0 1px;font-weight:700;" title="Remove drop">×</button>
        </span>
      `).join("");

      root.innerHTML = `
        <div class="roi-kpi-grid num mb-12">
          <div class="roi-kpi-tile"><div class="stat-tile-lbl">Maps / hr</div><div class="stat-tile-val">${mapsHr.toFixed(1)} <span class="dim" style="font-size:10px;">(${d.totalMaps || 0})</span></div></div>
          <div class="roi-kpi-tile"><div class="stat-tile-lbl">Net Profit</div><div class="stat-tile-val" style="color:${netEx >= 0 ? "#34d399" : "#f87171"};">${netEx >= 0 ? "+" : ""}${netEx.toFixed(1)} Ex</div><div class="dim" style="font-size:10px;">${netDiv >= 0 ? "+" : ""}${netDiv.toFixed(2)} Div</div></div>
          <div class="roi-kpi-tile"><div class="stat-tile-lbl">Ex / hr (Div/hr)</div><div class="stat-tile-val" style="color:var(--gold-bright);">${exHr.toFixed(0)} Ex/hr</div><div class="dim" style="font-size:10px;">${divHr.toFixed(2)} Div/hr</div></div>
          <div class="roi-kpi-tile"><div class="stat-tile-lbl">Avg Clear / Town</div><div class="stat-tile-val">${ctx.escHtml(avgClear)}</div><div class="dim" style="font-size:10px;">Town: ${townPct}%</div></div>
        </div>

        <div class="subbox mb-12" style="padding:8px 10px;display:flex;align-items:center;justify-content:space-between;gap:8px;flex-wrap:wrap;">
          <div style="display:flex;align-items:center;gap:5px;flex-wrap:wrap;">
            <span class="dim" style="font-size:10.5px;font-weight:600;">Quick Drop:</span>
            <button type="button" class="btn btn-sm btn-brass roi-quick-drop" data-qitem="Divine Orb" data-qqty="1">+1 Div</button>
            <button type="button" class="btn btn-sm roi-quick-drop" data-qitem="Exalted Orb" data-qqty="10">+10 Ex</button>
            <button type="button" class="btn btn-sm roi-quick-drop" data-qitem="Chaos Orb" data-qqty="1">+1 Chaos</button>
            <button type="button" class="btn btn-sm roi-quick-drop" data-qitem="Orb of Annulment" data-qqty="1">+1 Annul</button>
          </div>
          <div style="display:flex;align-items:center;gap:5px;">
            <span class="dim" style="font-size:10.5px;">Map Cost (Ex):</span>
            <input id="roiDefaultCostInput" type="number" min="0" step="0.5" value="${Number(roiDefaultMapCostEx || 0)}" style="width:58px;padding:3px 5px;font-size:11px;font-family:var(--mono);" />
            <button id="roiSaveCostBtn" type="button" class="btn btn-sm btn-ghost">Set</button>
          </div>
        </div>

        <div class="subbox mb-12" style="padding:8px 10px;border-color:${dumpStageActive ? "var(--cyan)" : "var(--border)"};">
          <div style="display:flex;align-items:center;justify-content:space-between;gap:8px;flex-wrap:wrap;">
            <div>
              <b style="font-size:11.5px;color:${dumpStageActive ? "#8bbef0" : "var(--text)"};">Dump-Tab Batch Valuation (Manual Ctrl+C)</b>
              <div class="dim" style="font-size:10.5px;">Hover currency/rune/core stacks in your dump tab &amp; press <b>Ctrl+C</b> while armed — zero scraping!</div>
            </div>
            <div style="display:flex;gap:5px;align-items:center;">
              <button id="roiToggleDumpStageBtn" type="button" class="btn btn-sm ${dumpStageActive ? "btn-blue" : ""}">${dumpStageActive ? "Price Clipboard Stacks: ON" : "Price Clipboard Stacks"}</button>
              ${dumpStage.length ? `<button id="roiCommitDumpBtn" type="button" class="btn btn-sm btn-green">Commit (+${dumpTot.toFixed(1)} Ex)</button><button id="roiClearDumpBtn" type="button" class="btn btn-sm btn-ghost">Clear</button>` : ""}
            </div>
          </div>
          ${dumpStage.length ? `<div style="display:flex;gap:4px;flex-wrap:wrap;margin-top:6px;">${dumpStage.map(s => `<span class="pill pill-blue pill-xs num">${s.qty}× ${ctx.escHtml(s.itemName)} (${Number(s.totalEx || 0).toFixed(1)} Ex)</span>`).join("")}</div>` : ""}
        </div>

        ${looseDrops.length ? `<div class="subbox mb-12" style="padding:7px 10px;"><div class="dim" style="font-size:10.5px;margin-bottom:4px;">Session Loose Drops (+${Number(d.looseDropsEx || 0).toFixed(1)} Ex)</div><div style="display:flex;gap:4px;flex-wrap:wrap;">${renderDropPills(looseDrops)}</div></div>` : ""}

        <div style="display:flex;flex-direction:column;gap:5px;max-height:240px;overflow-y:auto;">
          ${runs.length ? runs.slice(0, 20).map(r => `
            <div class="subbox" style="padding:7px 9px;">
              <div style="display:flex;align-items:center;justify-content:space-between;gap:8px;flex-wrap:wrap;font-size:11.5px;">
                <div>
                  <b>${ctx.escHtml(r.zone)}</b>
                  ${r.waystoneTier ? `<span class="pill pill-blue pill-xs num" style="margin-left:4px;">T${r.waystoneTier}</span>` : ""}
                  ${r.active ? `<span class="pill pill-green pill-xs" style="margin-left:4px;">Live</span>` : ""}
                  <span class="dim num"> · ${ctx.fmtSec(r.durationSec)}</span>
                </div>
                <div class="num" style="font-size:11px;">
                  <span class="dim">-${Number(r.costEx || 0).toFixed(1)} Ex</span>
                  <span style="margin-left:6px;font-weight:700;color:${r.netEx >= 0 ? "#34d399" : "#f87171"};">${r.netEx >= 0 ? "+" : ""}${Number(r.netEx || 0).toFixed(1)} Ex net</span>
                </div>
              </div>
              ${Array.isArray(r.drops) && r.drops.length ? `<div style="display:flex;gap:4px;flex-wrap:wrap;margin-top:5px;">${renderDropPills(r.drops)}</div>` : ""}
            </div>
          `).join("") : `<div class="dim" style="font-size:11.5px;padding:8px;text-align:center;">Endgame map runs auto-track from Client.txt — log drops via Ctrl+D "+ Log Drop" or Quick Chips above!</div>`}
        </div>
      `;

      root.querySelectorAll(".roi-quick-drop").forEach(b => {
        b.onclick = () => logQuickDrop(b.dataset.qitem, Number(b.dataset.qqty) || 1);
      });
      const saveCostBtn = document.getElementById("roiSaveCostBtn");
      if (saveCostBtn) {
        saveCostBtn.onclick = async () => {
          const inp = document.getElementById("roiDefaultCostInput");
          const val = Math.max(0, Number(inp && inp.value) || 0);
          const res = await ctx.apiFetch("/api/roi/map-cost", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({ costEx: val, setDefault: true })
          }).then(r => r.json()).catch(() => null);
          if (res && res.ok) {
            roiDefaultMapCostEx = val;
            if (res.summary) roiSessionData = { ...res.summary, ok: true, defaultMapCostEx: val };
            renderRoiLedger();
            ctx.showToast(`Default map investment set to ${val} Ex`);
          }
        };
      }
      const togDump = document.getElementById("roiToggleDumpStageBtn");
      if (togDump) {
        togDump.onclick = () => {
          dumpStageActive = !dumpStageActive;
          renderRoiLedger();
          ctx.showToast(dumpStageActive ? "Dump-Tab Valuation ARMED — Ctrl+C currency/rune stacks in PoE 2!" : "Dump-Tab Valuation paused");
        };
      }
      const commDump = document.getElementById("roiCommitDumpBtn");
      if (commDump) {
        commDump.onclick = async () => {
          const res = await ctx.apiFetch("/api/roi/dump-stage", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({ action: "commit" })
          }).then(r => r.json()).catch(() => null);
          if (res && res.ok && res.summary) {
            dumpStageActive = false;
            roiSessionData = { ...res.summary, ok: true, defaultMapCostEx: roiDefaultMapCostEx };
            renderRoiLedger();
            if (ctx.state.activeTab === "overview") ctx.renderOverview();
            ctx.showToast(`Committed ${res.committedCount || 0} stacks to session ledger!`);
          }
        };
      }
      const clrDump = document.getElementById("roiClearDumpBtn");
      if (clrDump) {
        clrDump.onclick = async () => {
          const res = await ctx.apiFetch("/api/roi/dump-stage", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({ action: "clear" })
          }).then(r => r.json()).catch(() => null);
          if (res && res.ok && res.summary) {
            roiSessionData = { ...res.summary, ok: true, defaultMapCostEx: roiDefaultMapCostEx };
            renderRoiLedger();
          }
        };
      }
      root.querySelectorAll(".roi-del-drop-btn").forEach(b => {
        b.onclick = async () => {
          const id = b.dataset.dropId;
          const res = await ctx.apiFetch(`/api/roi/drop/${encodeURIComponent(id)}`, { method: "DELETE" }).then(r => r.json()).catch(() => null);
          if (res && res.ok && res.summary) {
            roiSessionData = { ...res.summary, ok: true, defaultMapCostEx: roiDefaultMapCostEx };
            renderRoiLedger();
            if (ctx.state.activeTab === "overview") ctx.renderOverview();
          }
        };
      });
    }

    return {
      fetchRoiSession,
      logQuickDrop,
      stageClipboardStackForRoi,
      renderRoiLedger,
      getSessionData: () => roiSessionData,
      applySessionSummary: (summary) => {
        roiSessionData = { ...summary, ok: true, defaultMapCostEx: roiDefaultMapCostEx };
      },
      isDumpStageActive: () => dumpStageActive
    };
  };
})();
