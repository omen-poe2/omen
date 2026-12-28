/* ==========================================================================
   Omen v9.0 — Craft Studio: Visual Craft Sequence Simulator (Phase 3)
   Multi-Core Rust Monte Carlo (1k-50k runs), Debug Stepper, Cost Histogram,
   Per-Step Funnel, Shopping List, Rule 10 Export & Trade 2 Comparison.
   Classic deferred IIFE module (zero emojis, Obsidian & Burnished Gold UI).
   ========================================================================== */
(() => {
  "use strict";
  window.OmenModules = window.OmenModules || {};

  window.OmenModules.createCraftStudioSim = function createCraftStudioSim(ctx) {
    const simState = {
      recipeName: "PoE 2 Craft Recipe",
      baseCostEx: 2,
      trials: 5000,
      running: false,
      result: null,
      error: "",
      debugIdx: 0,
      steps: [],
      tradeCompUrl: ""
    };

    function nextStepId() {
      let n = simState.steps.length + 1;
      while (simState.steps.some(s => s.id === `s${n}`)) n++;
      return `s${n}`;
    }

    function ensureDefaultSteps(pool) {
      if (simState.steps.length > 0) return;
      const topGrp = pickTopNormalGroup(pool);
      const grpName = topGrp ? topGrp.group : "";
      simState.steps = [
        {
          id: "s1",
          label: "Greater Transmute for Target Mod",
          action: "greater_transmute",
          omens: [],
          param: "",
          unveilStrategy: "goal_first",
          routes: grpName ? [{
            label: `Hit ${grpName}`,
            goal: { groups: [{ op: "and", conditions: [{ condType: "mod_group", group: grpName, maxTierRank: 4 }] }] },
            nextStepId: "s2"
          }] : [],
          fallbackNext: grpName ? "RESTART" : "s2",
          maxLoops: 12,
          notes: ""
        },
        {
          id: "s2",
          label: "Augment Second Magic Affix",
          action: "greater_augment",
          omens: [],
          param: "",
          unveilStrategy: "goal_first",
          routes: [],
          fallbackNext: "s3",
          maxLoops: 5,
          notes: ""
        },
        {
          id: "s3",
          label: "Greater Regal to Rare",
          action: "greater_regal",
          omens: [],
          param: "",
          unveilStrategy: "goal_first",
          routes: [],
          fallbackNext: "s4",
          maxLoops: 5,
          notes: ""
        },
        {
          id: "s4",
          label: "Desecrate + Abyssal Echoes Finish",
          action: "preserved_bone",
          omens: ["Omen of Abyssal Echoes"],
          param: "",
          unveilStrategy: "max_pob_score",
          routes: [],
          fallbackNext: "SUCCESS",
          maxLoops: 3,
          notes: ""
        }
      ];
    }

    function pickTopNormalGroup(pool) {
      if (!pool || !Array.isArray(pool.groups)) return null;
      const norms = pool.groups.filter(g => g.pool === "normal");
      if (!norms.length) return null;
      norms.sort((a, b) => (b.maxDeltaScore || 0) - (a.maxDeltaScore || 0) || (b.groupWeight || 0) - (a.groupWeight || 0));
      return norms[0];
    }

    function loadPreset(presetKey, pool) {
      const topGrp = pickTopNormalGroup(pool);
      const g1 = topGrp ? topGrp.group : "";
      const norms = (pool && Array.isArray(pool.groups)) ? pool.groups.filter(g => g.pool === "normal") : [];
      const g2 = norms.length > 1 ? norms[1].group : g1;
      simState.result = null;
      simState.error = "";
      if (presetKey === "magic_starter") {
        simState.recipeName = "Magic-to-Rare Starter";
        simState.baseCostEx = 1;
        simState.steps = [];
        ensureDefaultSteps(pool);
      } else if (presetKey === "alchemy_whittle") {
        simState.recipeName = "Alchemy + Whittling Finish";
        simState.baseCostEx = 2;
        simState.steps = [
          {
            id: "s1",
            label: "Alchemy Base Roll",
            action: "alchemy",
            omens: [],
            param: "",
            unveilStrategy: "goal_first",
            routes: g1 ? [{
              label: `Hit ${g1} (T1-T4)`,
              goal: { groups: [{ op: "and", conditions: [{ condType: "mod_group", group: g1, maxTierRank: 4 }] }] },
              nextStepId: "s2"
            }] : [],
            fallbackNext: g1 ? "RESTART" : "s2",
            maxLoops: 10,
            notes: ""
          },
          {
            id: "s2",
            label: "Whittling + Greater Chaos Polish",
            action: "greater_chaos",
            omens: ["Omen of Whittling"],
            param: "",
            unveilStrategy: "goal_first",
            routes: g2 ? [{
              label: `Hit ${g2}`,
              goal: { groups: [{ op: "and", conditions: [{ condType: "mod_group", group: g2, maxTierRank: 4 }] }] },
              nextStepId: "SUCCESS"
            }] : [],
            fallbackNext: "LOOP",
            maxLoops: 8,
            notes: ""
          }
        ];
      } else if (presetKey === "desecrate_unveil") {
        simState.recipeName = "Rare Exalt + Echoes Desecration";
        simState.baseCostEx = 10;
        simState.steps = [
          {
            id: "s1",
            label: "Generate 4-Mod Rare Base",
            action: "alchemy",
            omens: [],
            param: "",
            unveilStrategy: "goal_first",
            routes: [],
            fallbackNext: "s2",
            maxLoops: 5,
            notes: ""
          },
          {
            id: "s2",
            label: "Greater Exalt Slam",
            action: "greater_exalt",
            omens: [],
            param: "",
            unveilStrategy: "goal_first",
            routes: [],
            fallbackNext: "s3",
            maxLoops: 5,
            notes: ""
          },
          {
            id: "s3",
            label: "Abyssal Echoes 1-of-6 Unveil",
            action: "preserved_bone",
            omens: ["Omen of Abyssal Echoes"],
            param: "",
            unveilStrategy: "max_pob_score",
            routes: [],
            fallbackNext: "SUCCESS",
            maxLoops: 3,
            notes: ""
          }
        ];
      } else if (presetKey === "catalysing_jewellery") {
        simState.recipeName = "Catalyst + Catalysing Exalt Finish";
        simState.baseCostEx = 5;
        simState.steps = [
          {
            id: "s1",
            label: "Alchemy Jewellery",
            action: "alchemy",
            omens: [],
            param: "",
            unveilStrategy: "goal_first",
            routes: [],
            fallbackNext: "s2",
            maxLoops: 5,
            notes: ""
          },
          {
            id: "s2",
            label: "Apply Attack Catalyst (+20%)",
            action: "catalyst",
            omens: [],
            param: "attack",
            unveilStrategy: "goal_first",
            routes: [],
            fallbackNext: "s3",
            maxLoops: 3,
            notes: ""
          },
          {
            id: "s3",
            label: "Catalysing Exaltation Slam",
            action: "exalt",
            omens: ["Omen of Catalysing Exaltation"],
            param: "",
            unveilStrategy: "goal_first",
            routes: [],
            fallbackNext: "SUCCESS",
            maxLoops: 3,
            notes: ""
          }
        ];
      }
    }

    function importFromCalculator(item, goalSpec, methodRow, pool) {
      simState.result = null;
      simState.error = "";
      simState.recipeName = `${item.baseName || "Item"} — Calculator Flow`;
      simState.baseCostEx = 1;
      const act = (methodRow && methodRow.action) || (item.rarity === "NORMAL" ? "alchemy" : (item.rarity === "MAGIC" ? "regal" : "exalt"));
      const omens = (methodRow && Array.isArray(methodRow.omens)) ? methodRow.omens.slice() : [];
      simState.steps = [
        {
          id: "s1",
          label: (methodRow && methodRow.name) || `Apply ${act}`,
          action: act,
          omens,
          param: (methodRow && methodRow.param) || "",
          unveilStrategy: "goal_first",
          routes: [{
            label: "Target Goal Matched",
            goal: JSON.parse(JSON.stringify(goalSpec || { groups: [] })),
            nextStepId: "SUCCESS"
          }],
          fallbackNext: item.rarity === "RARE" && act.includes("chaos") ? "LOOP" : "RESTART",
          maxLoops: 30,
          notes: "Imported from Goal Calculator"
        }
      ];
      if (!simState.steps[0].routes[0].goal.groups.length) {
        ensureDefaultSteps(pool);
      }
    }

    async function runSimulation(studio, debugMode) {
      if (!studio.activeBase || simState.running) return;
      ensureDefaultSteps(studio.pool);
      simState.running = true;
      simState.error = "";
      studio.render();
      try {
        const startItem = (studio.item && studio.item.affixes && studio.item.affixes.length > 0 && simState.steps[0] && !["transmute", "greater_transmute", "perfect_transmute", "alchemy"].includes(simState.steps[0].action))
          ? studio.item
          : null;
        const body = {
          recipe: {
            name: simState.recipeName || `${studio.activeBase.name} Recipe`,
            baseName: studio.activeBase.name,
            itemLevel: studio.item ? studio.item.itemLevel : 82,
            baseCostEx: Number(simState.baseCostEx) || 0,
            startItem,
            steps: simState.steps.map(s => ({
              id: s.id,
              label: s.label || s.action,
              action: s.action,
              omens: Array.isArray(s.omens) ? s.omens : [],
              param: s.param || undefined,
              unveilStrategy: s.unveilStrategy || "goal_first",
              routes: Array.isArray(s.routes) ? s.routes : [],
              fallbackNext: s.fallbackNext || "RESTART",
              maxLoops: Number(s.maxLoops) || 20,
              notes: s.notes || ""
            })),
            maxStepsPerTrial: 250
          },
          trials: debugMode ? 1 : (Number(simState.trials) || 5000),
          debugSingleTrial: !!debugMode
        };
        const res = await (await ctx.apiFetch("/api/craft/simulate", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify(body)
        })).json();
        if (res && res.ok) {
          simState.result = res;
          simState.debugIdx = 0;
        } else {
          simState.error = (res && res.error) || "Simulation failed.";
        }
      } catch (err) {
        simState.error = `Simulation error: ${err}`;
      } finally {
        simState.running = false;
        studio.render();
      }
    }

    function renderHistogramSvg(buckets, p50, p90) {
      if (!Array.isArray(buckets) || !buckets.length) return "";
      const maxC = Math.max(1, ...buckets.map(b => b.count || 0));
      const w = 440, h = 112, padL = 8, padR = 8, padT = 14, padB = 22;
      const innerW = w - padL - padR;
      const innerH = h - padT - padB;
      const barW = Math.max(8, (innerW / buckets.length) - 4);
      const bars = buckets.map((b, i) => {
        const bh = Math.max(2, Math.round(((b.count || 0) / maxC) * innerH));
        const x = padL + i * (innerW / buckets.length) + 2;
        const y = padT + (innerH - bh);
        const isP90 = b.fromEx <= p90 && b.toEx >= p90;
        const isP50 = b.fromEx <= p50 && b.toEx >= p50;
        const fill = isP50 ? "#e8c57b" : (isP90 ? "#c94a4a" : "rgba(200, 158, 79, 0.56)");
        return `<g>
          <rect x="${x.toFixed(1)}" y="${y.toFixed(1)}" width="${barW.toFixed(1)}" height="${bh}" rx="2" fill="${fill}">
            <title>${b.fromEx.toFixed(1)} - ${b.toEx.toFixed(1)} Ex: ${b.count} runs (${b.pct}%)</title>
          </rect>
          ${i === 0 || i === Math.floor(buckets.length / 2) || i === buckets.length - 1
            ? `<text x="${(x + barW / 2).toFixed(1)}" y="${h - 5}" text-anchor="middle" fill="#8b95a5" font-size="9">${Math.round(b.fromEx)}Ex</text>`
            : ""}
        </g>`;
      }).join("");
      return `<svg class="cs-hist-svg" viewBox="0 0 ${w} ${h}" role="img" aria-label="Cost distribution histogram">${bars}</svg>`;
    }

    function render(studio) {
      ensureDefaultSteps(studio.pool);
      const methods = (studio.catalog && Array.isArray(studio.catalog.methods)) ? studio.catalog.methods : [];
      const omensCat = (studio.catalog && Array.isArray(studio.catalog.omens)) ? studio.catalog.omens : [];
      const normGroups = (studio.pool && Array.isArray(studio.pool.groups))
        ? studio.pool.groups.filter(g => g.pool === "normal")
        : [];
      const r = simState.result;

      const stepsHtml = simState.steps.map((s, idx) => {
        const compatOmens = omensCat.filter(o => !o.appliesTo.length || o.appliesTo.includes(s.action));
        const route = (s.routes && s.routes[0]) || null;
        const cond0 = (route && route.goal && route.goal.groups && route.goal.groups[0] && route.goal.groups[0].conditions && route.goal.groups[0].conditions[0]) || null;
        return `<div class="cs-sim-node" data-sim-step-idx="${idx}">
          <div class="cs-sim-node-hdr">
            <span class="pill pill-amber pill-xs num">Step ${idx + 1} (${ctx.escHtml(s.id)})</span>
            <input type="text" class="cs-input cs-sim-label-inp" data-sim-field="label" data-sim-idx="${idx}" value="${ctx.escHtml(s.label || "")}" placeholder="Step label..." />
            <div class="cs-sim-node-btns">
              <button type="button" class="btn btn-xs btn-ghost" data-sim-dup="${idx}" title="Duplicate step">Copy</button>
              ${simState.steps.length > 1 ? `<button type="button" class="btn btn-xs btn-ghost" data-sim-del="${idx}" title="Remove step">×</button>` : ""}
            </div>
          </div>
          <div class="cs-sim-node-grid">
            <label class="cs-field-inline">
              <span>Method</span>
              <select class="cs-select" data-sim-field="action" data-sim-idx="${idx}">
                ${methods.map(m => `<option value="${ctx.escHtml(m.id)}" ${m.id === s.action ? "selected" : ""}>${ctx.escHtml(m.name)}</option>`).join("")}
                <option value="check_only" ${s.action === "check_only" ? "selected" : ""}>Condition Check Only</option>
              </select>
            </label>
            <label class="cs-field-inline">
              <span>If Unmatched</span>
              <select class="cs-select" data-sim-field="fallbackNext" data-sim-idx="${idx}">
                <option value="RESTART" ${s.fallbackNext === "RESTART" ? "selected" : ""}>Restart Base</option>
                <option value="LOOP" ${s.fallbackNext === "LOOP" ? "selected" : ""}>Loop Same Step</option>
                <option value="SUCCESS" ${s.fallbackNext === "SUCCESS" ? "selected" : ""}>Finish (SUCCESS)</option>
                <option value="STOP" ${s.fallbackNext === "STOP" ? "selected" : ""}>Stop (FAIL)</option>
                ${simState.steps.map(other => `<option value="${ctx.escHtml(other.id)}" ${s.fallbackNext === other.id ? "selected" : ""}>Jump -> ${ctx.escHtml(other.id)}</option>`).join("")}
              </select>
            </label>
            <label class="cs-field-inline">
              <span>Max Loops</span>
              <input type="number" min="1" max="100" class="cs-input cs-num-sm" data-sim-field="maxLoops" data-sim-idx="${idx}" value="${Number(s.maxLoops) || 15}" />
            </label>
          </div>
          ${compatOmens.length ? `<div class="cs-sim-omen-row">
            <span class="dim" style="font-size:10.5px;">Omens:</span>
            ${compatOmens.slice(0, 8).map(om => {
              const on = Array.isArray(s.omens) && s.omens.includes(om.name);
              return `<button type="button" class="cs-omen-chip ${on ? "is-on" : ""}" data-sim-omen="${ctx.escHtml(om.name)}" data-sim-idx="${idx}" title="${ctx.escHtml(om.shortDesc)}">${ctx.escHtml(om.name.replace(/^Omen of (the )?/i, ""))}</button>`;
            }).join("")}
          </div>` : ""}
          <div class="cs-sim-route-row">
            <span class="dim" style="font-size:10.5px;">IF Mod Group:</span>
            <select class="cs-select" data-sim-route-grp="${idx}">
              <option value="">(Unconditional -> always follow fallback)</option>
              ${normGroups.map(g => `<option value="${ctx.escHtml(g.group)}" ${cond0 && cond0.group === g.group ? "selected" : ""}>[${g.kind[0]}] ${ctx.escHtml(g.topText || g.group)} (${ctx.fmtPobPct(g.maxDeltaDpsPct)} DPS)</option>`).join("")}
            </select>
            ${cond0 ? `<select class="cs-select cs-select-xs" data-sim-route-tier="${idx}" title="Max Tier Rank">
              ${[1, 2, 3, 4, 5, 0].map(t => `<option value="${t}" ${(cond0.maxTierRank || 0) === t ? "selected" : ""}>${t === 0 ? "Any T" : `T1-T${t}`}</option>`).join("")}
            </select>
            <span class="dim" style="font-size:10.5px;">-></span>
            <select class="cs-select cs-select-xs" data-sim-route-next="${idx}">
              <option value="SUCCESS" ${route && route.nextStepId === "SUCCESS" ? "selected" : ""}>SUCCESS</option>
              ${simState.steps.map(other => `<option value="${ctx.escHtml(other.id)}" ${route && route.nextStepId === other.id ? "selected" : ""}>${ctx.escHtml(other.id)}</option>`).join("")}
            </select>` : ""}
          </div>
        </div>`;
      }).join("");

      let resultsHtml = `<div class="cs-empty-panel">Build or pick a PoE 2 1.0.1.1 recipe preset on the left, then run <b>Multi-Core Rust Monte Carlo</b> (up to 50,000 trials in milliseconds) or step through a live <b>Debug 1 Trial</b>.</div>`;
      if (simState.error) {
        resultsHtml = `<div class="cs-alert-err">${ctx.escHtml(simState.error)}</div>`;
      } else if (r && r.ok) {
        const dbgFrames = Array.isArray(r.debugTrace) ? r.debugTrace : [];
        const dbgHtml = dbgFrames.length ? (() => {
          const idx = Math.min(simState.debugIdx, dbgFrames.length - 1);
          const f = dbgFrames[idx];
          return `<div class="cs-card mt-10">
            <div class="cs-card-hdr">
              <b>Debug Trial Playback (Step ${idx + 1} / ${dbgFrames.length})</b>
              <div style="display:flex;gap:5px;">
                <button type="button" class="btn btn-xs btn-ghost" id="csDbgPrevBtn" ${idx <= 0 ? "disabled" : ""}>Prev</button>
                <button type="button" class="btn btn-xs btn-ghost" id="csDbgNextBtn" ${idx >= dbgFrames.length - 1 ? "disabled" : ""}>Next</button>
                <button type="button" class="btn btn-xs btn-brass" id="csDbgLoadBtn">Load Into Workbench</button>
              </div>
            </div>
            <div style="font-size:11.5px;margin-bottom:6px;">
              <span class="pill pill-amber pill-xs">${ctx.escHtml(f.stepId)}</span>
              <b>${ctx.escHtml(f.summary)}</b>
              <span class="dim num"> · Spent: ${f.spentTotalEx} Ex · Next: ${ctx.escHtml(f.transition)}</span>
            </div>
            <pre class="cs-raw-preview">${ctx.escHtml(f.rawText)}</pre>
          </div>`;
        })() : "";

        resultsHtml = `
          <div class="cs-sim-kpis num">
            <div class="cs-kpi"><div class="cs-kpi-lbl">Success Rate</div><div class="cs-kpi-val ${r.successRatePct >= 80 ? "is-good" : "is-amber"}">${r.successRatePct}%</div><div class="cs-kpi-sub">${r.successes}/${r.trialsRun} runs</div></div>
            <div class="cs-kpi"><div class="cs-kpi-lbl">Median (P50)</div><div class="cs-kpi-val is-gold">${r.p50CostEx} Ex</div><div class="cs-kpi-sub">${r.p50CostDiv} Div</div></div>
            <div class="cs-kpi"><div class="cs-kpi-lbl">Mean Cost</div><div class="cs-kpi-val">${r.meanCostEx} Ex</div><div class="cs-kpi-sub">${r.meanCostDiv} Div</div></div>
            <div class="cs-kpi"><div class="cs-kpi-lbl">Unlucky (P90)</div><div class="cs-kpi-val is-warn">${r.p90CostEx} Ex</div><div class="cs-kpi-sub">${r.p90CostDiv} Div</div></div>
            <div class="cs-kpi"><div class="cs-kpi-lbl">Avg Bases</div><div class="cs-kpi-val">${r.avgBasesUsed}</div><div class="cs-kpi-sub">${r.elapsedMs}ms · ${r.threadsUsed} cores</div></div>
          </div>
          ${r.histogram && r.histogram.length ? `<div class="cs-card mt-10">
            <div class="cs-card-hdr"><b>Cost Distribution Histogram (Gold = P50 · Crimson = P90)</b><span class="dim num">Min ${r.minCostEx} Ex · P25 ${r.p25CostEx} · P75 ${r.p75CostEx} · P99 ${r.p99CostEx} Ex</span></div>
            ${renderHistogramSvg(r.histogram, r.p50CostEx, r.p90CostEx)}
          </div>` : ""}
          ${dbgHtml}
          <div class="cs-sim-two-col mt-10">
            <div class="cs-card">
              <div class="cs-card-hdr"><b>Shopping List (Avg / P90)</b></div>
              <table class="cs-tbl num">
                <thead><tr><th>Material</th><th>Avg</th><th>P90</th><th>Avg Ex</th></tr></thead>
                <tbody>
                  ${(r.shoppingList || []).slice(0, 10).map(sh => `<tr><td>${ctx.escHtml(sh.name)}</td><td>${sh.avgQty}</td><td>${sh.p90Qty}</td><td style="color:var(--gold);">${sh.avgCostEx}</td></tr>`).join("")}
                </tbody>
              </table>
            </div>
            <div class="cs-card">
              <div class="cs-card-hdr"><b>Step Funnel Breakdown</b></div>
              <table class="cs-tbl num">
                <thead><tr><th>Step</th><th>Runs</th><th>Restarts</th><th>Avg Ex</th></tr></thead>
                <tbody>
                  ${(r.funnel || []).map(fn => `<tr><td>${ctx.escHtml(fn.label)}</td><td>${fn.executions}</td><td>${fn.restarts}</td><td>${fn.avgSpentEx}</td></tr>`).join("")}
                </tbody>
              </table>
            </div>
          </div>
          ${(r.sampleOutcomes && r.sampleOutcomes.length) ? `<div class="cs-card mt-10">
            <div class="cs-card-hdr">
              <b>Sample Winning Outcomes</b>
              <div style="display:flex;gap:6px;">
                <button type="button" class="btn btn-xs btn-ghost" id="csCopyRule10Btn">Copy Rule 10 Markdown</button>
                <button type="button" class="btn btn-xs btn-brass" id="csSimTradeCompBtn">Compare Median Sample vs. Trade 2</button>
              </div>
            </div>
            <div class="cs-sample-grid">
              ${r.sampleOutcomes.map((so, i) => `<div class="cs-sample-card">
                <div class="cs-sample-hdr num"><span>${i === 0 ? "Lucky" : (i === 1 ? "Median" : "Expensive")} · ${so.costEx} Ex (${so.basesUsed} base${so.basesUsed > 1 ? "s" : ""})</span><button type="button" class="btn btn-xs btn-ghost" data-sim-load-sample="${i}">Load</button></div>
                <pre class="cs-raw-preview">${ctx.escHtml(so.rawText)}</pre>
              </div>`).join("")}
            </div>
          </div>` : ""}
        `;
      }

      return `<div class="cs-sim-layout">
        <div class="cs-sim-left">
          <div class="cs-card">
            <div class="cs-card-hdr">
              <b>Crafting Sequence Flowchart</b>
              <div style="display:flex;gap:5px;flex-wrap:wrap;">
                <button type="button" class="btn btn-xs btn-ghost" data-sim-preset="magic_starter">Magic Starter</button>
                <button type="button" class="btn btn-xs btn-ghost" data-sim-preset="alchemy_whittle">Alch + Whittle</button>
                <button type="button" class="btn btn-xs btn-ghost" data-sim-preset="desecrate_unveil">Echoes Unveil</button>
                <button type="button" class="btn btn-xs btn-ghost" data-sim-preset="catalysing_jewellery">Catalyst Exalt</button>
              </div>
            </div>
            <div class="cs-sim-meta-row">
              <label class="cs-field-inline" style="flex:2;"><span>Recipe Name</span><input id="csSimNameInp" class="cs-input" type="text" value="${ctx.escHtml(simState.recipeName)}" /></label>
              <label class="cs-field-inline"><span>Base Cost (Ex)</span><input id="csSimBaseCostInp" class="cs-input cs-num-sm" type="number" min="0" step="0.5" value="${simState.baseCostEx}" /></label>
              <label class="cs-field-inline"><span>Trials</span>
                <select id="csSimTrialsSel" class="cs-select">
                  ${[1000, 5000, 10000, 25000, 50000].map(t => `<option value="${t}" ${Number(simState.trials) === t ? "selected" : ""}>${t.toLocaleString()}</option>`).join("")}
                </select>
              </label>
            </div>
            <div class="cs-sim-nodes-list">${stepsHtml}</div>
            <div class="cs-sim-footer-actions">
              <button type="button" class="btn btn-sm btn-ghost" id="csSimAddStepBtn">+ Add Step</button>
              <div style="display:flex;gap:6px;">
                <button type="button" class="btn btn-sm btn-ghost" id="csSimDebugBtn" ${simState.running ? "disabled" : ""}>Debug 1 Trial</button>
                <button type="button" class="btn btn-sm btn-brass" id="csSimRunBtn" ${simState.running ? "disabled" : ""}>${simState.running ? "Simulating..." : `Run ${Number(simState.trials).toLocaleString()} Trials`}</button>
              </div>
            </div>
          </div>
        </div>
        <div class="cs-sim-right">${resultsHtml}</div>
      </div>`;
    }

    function bindEvents(root, studio) {
      const nameInp = root.querySelector("#csSimNameInp");
      if (nameInp) nameInp.oninput = () => { simState.recipeName = nameInp.value; };
      const costInp = root.querySelector("#csSimBaseCostInp");
      if (costInp) costInp.onchange = () => { simState.baseCostEx = Math.max(0, Number(costInp.value) || 0); };
      const triSel = root.querySelector("#csSimTrialsSel");
      if (triSel) triSel.onchange = () => { simState.trials = Number(triSel.value) || 5000; studio.render(); };

      root.querySelectorAll("[data-sim-preset]").forEach(btn => {
        btn.onclick = () => { loadPreset(btn.dataset.simPreset, studio.pool); studio.render(); };
      });
      root.querySelectorAll("[data-sim-field]").forEach(el => {
        const fn = () => {
          const idx = Number(el.dataset.simIdx);
          const f = el.dataset.simField;
          if (!simState.steps[idx]) return;
          simState.steps[idx][f] = f === "maxLoops" ? (Number(el.value) || 15) : el.value;
          if (f === "action") {
            simState.steps[idx].omens = [];
            studio.render();
          }
        };
        el.onchange = fn;
        if (el.tagName === "INPUT") el.oninput = fn;
      });
      root.querySelectorAll("[data-sim-omen]").forEach(btn => {
        btn.onclick = () => {
          const idx = Number(btn.dataset.simIdx);
          const name = btn.dataset.simOmen;
          const s = simState.steps[idx];
          if (!s) return;
          s.omens = Array.isArray(s.omens) ? s.omens : [];
          if (s.omens.includes(name)) s.omens = s.omens.filter(x => x !== name);
          else s.omens.push(name);
          studio.render();
        };
      });
      root.querySelectorAll("[data-sim-route-grp]").forEach(sel => {
        sel.onchange = () => {
          const idx = Number(sel.dataset.simRouteGrp);
          const grp = sel.value;
          const s = simState.steps[idx];
          if (!s) return;
          if (!grp) {
            s.routes = [];
          } else {
            const nextId = (simState.steps[idx + 1] && simState.steps[idx + 1].id) || "SUCCESS";
            s.routes = [{
              label: `Hit ${grp}`,
              goal: { groups: [{ op: "and", conditions: [{ condType: "mod_group", group: grp, maxTierRank: 3 }] }] },
              nextStepId: nextId
            }];
          }
          studio.render();
        };
      });
      root.querySelectorAll("[data-sim-route-tier]").forEach(sel => {
        sel.onchange = () => {
          const idx = Number(sel.dataset.simRouteTier);
          const t = Number(sel.value) || 0;
          const c = simState.steps[idx] && simState.steps[idx].routes[0] && simState.steps[idx].routes[0].goal.groups[0].conditions[0];
          if (c) c.maxTierRank = t > 0 ? t : undefined;
        };
      });
      root.querySelectorAll("[data-sim-route-next]").forEach(sel => {
        sel.onchange = () => {
          const idx = Number(sel.dataset.simRouteNext);
          if (simState.steps[idx] && simState.steps[idx].routes[0]) {
            simState.steps[idx].routes[0].nextStepId = sel.value;
          }
        };
      });
      root.querySelectorAll("[data-sim-dup]").forEach(btn => {
        btn.onclick = () => {
          const idx = Number(btn.dataset.simDup);
          const copy = JSON.parse(JSON.stringify(simState.steps[idx]));
          copy.id = nextStepId();
          simState.steps.splice(idx + 1, 0, copy);
          studio.render();
        };
      });
      root.querySelectorAll("[data-sim-del]").forEach(btn => {
        btn.onclick = () => {
          const idx = Number(btn.dataset.simDel);
          if (simState.steps.length > 1) {
            simState.steps.splice(idx, 1);
            studio.render();
          }
        };
      });
      const addBtn = root.querySelector("#csSimAddStepBtn");
      if (addBtn) {
        addBtn.onclick = () => {
          simState.steps.push({
            id: nextStepId(),
            label: "Exalted Orb Slam",
            action: "exalt",
            omens: [],
            param: "",
            unveilStrategy: "goal_first",
            routes: [],
            fallbackNext: "SUCCESS",
            maxLoops: 10,
            notes: ""
          });
          studio.render();
        };
      }
      const runBtn = root.querySelector("#csSimRunBtn");
      if (runBtn) runBtn.onclick = () => runSimulation(studio, false);
      const dbgBtn = root.querySelector("#csSimDebugBtn");
      if (dbgBtn) dbgBtn.onclick = () => runSimulation(studio, true);

      const pBtn = root.querySelector("#csDbgPrevBtn");
      if (pBtn) pBtn.onclick = () => { simState.debugIdx = Math.max(0, simState.debugIdx - 1); studio.render(); };
      const nBtn = root.querySelector("#csDbgNextBtn");
      if (nBtn) nBtn.onclick = () => { simState.debugIdx++; studio.render(); };
      const loadDbgBtn = root.querySelector("#csDbgLoadBtn");
      if (loadDbgBtn && simState.result && simState.result.debugTrace && simState.result.debugTrace[simState.debugIdx]) {
        loadDbgBtn.onclick = () => {
          studio.loadCraftItemObject(simState.result.debugTrace[simState.debugIdx].item, "Loaded debug trial frame");
        };
      }
      root.querySelectorAll("[data-sim-load-sample]").forEach(btn => {
        btn.onclick = () => {
          const i = Number(btn.dataset.simLoadSample);
          const so = simState.result && simState.result.sampleOutcomes && simState.result.sampleOutcomes[i];
          if (so && so.item) studio.loadCraftItemObject(so.item, `Loaded sample outcome (${so.costEx} Ex)`);
        };
      });
      const r10Btn = root.querySelector("#csCopyRule10Btn");
      if (r10Btn && simState.result && simState.result.rule10Markdown) {
        r10Btn.onclick = () => {
          ctx.copyText(simState.result.rule10Markdown, "Copied Rule 10 Markdown!");
        };
      }
      const trBtn = root.querySelector("#csSimTradeCompBtn");
      if (trBtn && simState.result && simState.result.sampleOutcomes && simState.result.sampleOutcomes.length) {
        trBtn.onclick = async () => {
          const med = simState.result.sampleOutcomes[Math.min(1, simState.result.sampleOutcomes.length - 1)];
          const res = await (await ctx.apiFetch("/api/craft/eval", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({ item: med.item })
          })).json().catch(() => null);
          if (res && res.ok && res.tradeUrl) {
            ctx.openExternalUrl(res.tradeUrl);
            ctx.showToast(`Opened Trade 2 Instant Buyout vs. P50 ${simState.result.p50CostEx} Ex / P90 ${simState.result.p90CostEx} Ex`);
          } else {
            ctx.showToast("Could not build Trade 2 comparison URL for this sample.");
          }
        };
      }
    }

    return { render, bindEvents, importFromCalculator, loadPreset };
  };
})();
