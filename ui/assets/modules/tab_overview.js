/* ==========================================================================
   Omen — Overview Tab (Command Center, Target Gap, Next 3 Moves & Campaign)
   ========================================================================== */
(() => {
  "use strict";
  window.OmenModules = window.OmenModules || {};

  window.OmenModules.createOverviewTab = function createOverviewTab(ctx) {
    let overviewZoneOverrideKey = null;
    let overviewEndgameBonusesOpen = false;

    function countEmptyRuneSockets() {
      const sheet = ctx.pobSheet;
      if (sheet && sheet.equippedSlots && typeof sheet.equippedSlots === "object") {
        const entries = Array.isArray(sheet.equippedSlots)
          ? sheet.equippedSlots.map((sl, i) => [String(i), sl])
          : Object.entries(sheet.equippedSlots);
        if (entries.length > 0) {
          let empty = 0;
          for (const [slotKey, sl] of entries) {
            if (!sl || !sl.name) continue;
            const slotLabel = String(sl.slot || sl.slotName || slotKey || "");
            if (/\b(?:swap|set\s*3)\b/i.test(slotLabel)) continue;
            const tot = Number(sl.sockets || sl.runeSockets || 0);
            const filled = Number(sl.runesFilled || (Array.isArray(sl.runes) ? sl.runes.length : 0));
            if (tot > filled) empty += (tot - filled);
          }
          return empty;
        }
      }
      const eff = ctx.getEffectiveGearMap();
      let emptyRaw = 0;
      for (const k of ["Weapon", "Weapon2", "BodyArmour", "Helm", "Gloves", "Boots", "Belt"]) {
        const it = eff[k];
        if (!it || !it.raw) continue;
        const sm = it.raw.match(/^Sockets:\s*([^\r\n]+)/im);
        if (!sm) continue;
        const cleanedSockets = sm[1].replace(/\([^)]*\)/g, " ");
        const sCount = (cleanedSockets.match(/\b[SRGBW]\b/gi) || []).length;
        const runeLines = (it.raw.match(/^\s*Rune:\s*(?!None\b).+/gim) || []).length;
        const filledCnt = runeLines > 0
          ? Math.min(sCount, runeLines)
          : (/\(rune\)|\(soul core\)|\(augment\)|\{rune\}|iron rune|storm rune|glacial rune|desert rune|vision rune|mind rune|body rune|rebirth rune|inspiration rune|soul core|talisman|idol of|primate idol/i.test(it.raw) ? sCount : 0);
        if (sCount > filledCnt) emptyRaw += (sCount - filledCnt);
      }
      return emptyRaw;
    }

    function renderActsAndTools() {
      ctx.renderDynamicClassRegex();

      const acts = ctx.ACTS;
      const all = acts.flatMap(a => a.items);
      const progEl = document.getElementById("overallProgress");
      if (progEl) progEl.textContent = `${all.filter(i => ctx.state.checked[i.id]).length}/${all.length}`;

      const autoCntEl = document.getElementById("autoBonusCount");
      const autoCount = all.filter(i => ctx.autoCheckedSet.has(i.id)).length;
      if (autoCntEl) {
        autoCntEl.style.display = autoCount > 0 ? "inline-flex" : "none";
        autoCntEl.textContent = `${autoCount} Auto`;
      }

      const activeActKey = ctx.detectCurrentActKey();
      const resolvedFilter = (!ctx.state.actFilter || ctx.state.actFilter === "AUTO") ? activeActKey : ctx.state.actFilter;

      const bar = document.getElementById("actFilterBar");
      if (bar) {
        bar.innerHTML = [
          `<button type="button" data-act="AUTO" class="btn btn-sm ${(!ctx.state.actFilter || ctx.state.actFilter === "AUTO") ? "btn-blue active" : ""}" title="Auto-follow your current Act (${ctx.escHtml(activeActKey)})">${ctx.escHtml(activeActKey)} (Now)</button>`,
          `<button type="button" data-act="ALL" class="btn btn-sm ${ctx.state.actFilter === "ALL" ? "btn-blue active" : ""}">All Acts</button>`,
          ...acts.map(a => `<button type="button" data-act="${a.act}" class="btn btn-sm ${ctx.state.actFilter === a.act ? "btn-blue active" : ""}">${a.act.replace("Act ", "A")}</button>`)
        ].join("");
        bar.querySelectorAll("button").forEach(btn => {
          btn.onclick = () => { ctx.state.actFilter = btn.dataset.act; ctx.saveState(); renderActsAndTools(); };
        });
      }

      const visible = resolvedFilter === "ALL" ? acts : acts.filter(a => a.act === resolvedFilter);
      const wrap = document.getElementById("actsContainer");
      if (wrap) {
        const guidePack = ctx.activeGuidePack;
        const arcMerc = ctx.isArcMercBuild();
        wrap.innerHTML = visible.map(a => {
          const rows = a.items.filter(i => !(ctx.state.hideDone && ctx.state.checked[i.id])).map(i => {
            const d = !!ctx.state.checked[i.id];
            const isAuto = ctx.autoCheckedSet.has(i.id);
            const qChoice = guidePack && guidePack.questChoices && guidePack.questChoices[i.id];
            const taskTxt = (i.id === "a2_asc1" && !arcMerc)
              ? "Balbala's Barya → 1st Ascendancy"
              : i.task;
            return `<label class="subbox check-card" style="opacity:${d ? 0.54 : 1};">
              <input type="checkbox" data-id="${i.id}" ${d ? "checked" : ""} />
              <div style="flex:1;min-width:0;">
                <b style="${d ? "text-decoration:line-through;" : "color:var(--text);"}">${ctx.escHtml(i.reward)}</b>
                ${isAuto ? `<span class="pill pill-green pill-xs" style="margin-left:5px;" title="Auto-detected from PoE 2 Client.txt">Auto</span>` : ""}
                <span class="muted"> · ${ctx.escHtml(i.zone)}: ${ctx.escHtml(taskTxt)}</span>
                ${qChoice ? `<div style="font-size:10.5px;color:var(--gold);margin-top:2px;">Guide Pick: ${ctx.formatSafeGuideText(qChoice)}</div>` : ""}
              </div>
            </label>`;
          }).join("");
          return `<div><div style="font-weight:600;color:var(--text-2);font-size:12px;margin-bottom:5px;">${a.act}</div><div style="display:flex;flex-direction:column;gap:5px;">${rows || `<div class="dim" style="font-size:11.5px;">${ctx.ico("check")} All permanent bonuses checked</div>`}</div></div>`;
        }).join("");
        wrap.querySelectorAll('input[type="checkbox"]').forEach(cb => {
          cb.onchange = () => {
            const id = cb.dataset.id;
            const checked = cb.checked;
            ctx.state.checked[id] = checked;
            if (!checked) ctx.autoCheckedSet.delete(id);
            ctx.saveState();
            ctx.renderAll();
            if (ctx.isLocalBridge && id) {
              ctx.apiFetch("/api/bonuses", {
                method: "POST",
                headers: { "Content-Type": "application/json" },
                body: JSON.stringify({ toggle: { id, checked } })
              }).then(r => r.json()).then(res => {
                if (res && res.ok) {
                  if (typeof res.stateRev === "number") {
                    ctx.advanceServerStateRev(res.stateRev);
                    if (typeof ctx.resetHudPostCache === "function") ctx.resetHudPostCache();
                  }
                  if (Array.isArray(res.autoCheckedBonuses)) {
                    ctx.autoCheckedSet.clear();
                    for (const bid of res.autoCheckedBonuses) {
                      if (bid) ctx.autoCheckedSet.add(bid);
                    }
                    renderActsAndTools();
                  }
                }
              }).catch(() => {});
            }
            ctx.syncHud();
          };
        });
      }

      const hdBtn = document.getElementById("hideDoneToggle");
      if (hdBtn) {
        hdBtn.textContent = ctx.state.hideDone ? "Show Checked" : "Hide Checked";
        hdBtn.onclick = () => {
          ctx.state.hideDone = !ctx.state.hideDone;
          ctx.saveState();
          renderActsAndTools();
        };
      }
      const rstBtn = document.getElementById("resetChecks");
      if (rstBtn) {
        rstBtn.onclick = (e) => {
          ctx.confirmTwice(e.currentTarget, "Reset", () => {
            ctx.state.checked = {};
            ctx.autoCheckedSet.clear();
            ctx.saveState();
            ctx.renderAll();
            if (ctx.isLocalBridge) {
              ctx.apiFetch("/api/bonuses", {
                method: "POST",
                headers: { "Content-Type": "application/json" },
                body: JSON.stringify({ reset: true })
              }).then(r => r.json()).then(res => {
                if (res && res.ok) {
                  if (typeof res.stateRev === "number") {
                    ctx.advanceServerStateRev(res.stateRev);
                    if (typeof ctx.resetHudPostCache === "function") ctx.resetHudPostCache();
                  }
                  if (Array.isArray(res.autoCheckedBonuses)) {
                    ctx.autoCheckedSet.clear();
                    for (const bid of res.autoCheckedBonuses) {
                      if (bid) ctx.autoCheckedSet.add(bid);
                    }
                    renderActsAndTools();
                  }
                }
              }).catch(() => {});
            }
            ctx.syncHud();
            ctx.showToast("Reset campaign checklist");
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

      const sum = ctx.computeGearSummary();
      const arcMerc = ctx.isArcMercBuild();
      const sheet = ctx.pobSheet;
      const effLvl = Number((sheet && sheet.level) || ctx.state.level || 1);
      const m = (sheet && sheet.metrics) ? sheet.metrics : null;
      const bossInfo = ctx.getBossDpsInfo(sheet);
      const manaInfo = ctx.getManaSustainInfo(sheet);
      const spInfo = ctx.getStrictSpiritInfo(sheet);
      const pobImport = ctx.pobImportState;
      const hasPobImport = !!(pobImport && pobImport.nodes && pobImport.nodes.size > 0);

      // 1. 30-Second First-Run Onboarding Wizard (re-openable anytime from Sync Center)
      if (onbEl && ctx.onboardingWizardMod) {
        ctx.onboardingWizardMod.render(onbEl, { equippedCount: sum.equippedCount, hasPobImport });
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

      const clearSkillLabel = (sheet && sheet.clearSkillName) || (arcMerc ? "Galvanic Rounds" : "Main Skill");
      const clearDpsTxt = m ? ctx.fmtPobNum(m.combinedDps) : (sum.xbowDps ? `${Math.round(sum.xbowDps)} Wep` : "—");
      const clearSubTxt = m ? `${clearSkillLabel} · ${Number(m.speed || 0).toFixed(2)}/s` : (ctx.pobEngineStatus.booting ? "PoB2 booting…" : "Scan weapon (F6)");

      const bossValTxt = bossInfo ? ctx.fmtPobNum(bossInfo.dps) : "—";
      const ehpValTxt = m ? ctx.fmtPobNum(m.totalEhp) : "—";
      const worstHitTxt = m ? `Worst: ${m.worstMaxHitType} ${ctx.fmtPobNum(m.worstMaxHit)}` : `Life +${sum.totalGearLife || 0} (gear)`;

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
        ctx.pobSkillsCustomActive ||
        (Array.isArray(ctx.state.freeformNodeIds) && ctx.state.freeformNodeIds.length > 0) ||
        (sheet && sheet.equippedSlots && Object.keys(sheet.equippedSlots).length > 0)
      );
      const hasCharNow = ctx.hasLoadedCharacter();
      const activeClsLbl = ctx.getActiveClassLabel();
      const onbClsLbl = String((ctx.state && ctx.state.onboardingClass) || "").trim();
      const emptyRuneCntV = countEmptyRuneSockets();
      const chaosReq = effLvl < 65 ? 0 : 20;
      const isMinionSheet = Boolean(m && m.isMinionDps);
      const mainDpsLabel = isMinionSheet ? "Minion DPS" : "Clear DPS";
      const lifePoolStr = m
        ? `${ctx.fmtPobInt(m.life || 0)} Life${(m.energyShield || 0) >= 30 ? ` · ${ctx.fmtPobInt(m.energyShield)} ES` : ""}${(m.ward || 0) >= 10 ? ` · ${ctx.fmtPobInt(m.ward)} Ward` : ""}`
        : "Waiting for PoB2";
      const weakestEleName = fRes <= cRes && fRes <= lRes ? "Fire" : (cRes <= lRes ? "Cold" : "Lightning");
      const pobLiveReady = Boolean(ctx.pobEngineStatus && ctx.pobEngineStatus.ready);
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
          tip: hasManaData ? `Pool ${ctx.fmtPobInt(m ? m.mana : 0)} · Burn ${burnRate.toFixed(1)}/s vs Recovery ${recRate.toFixed(1)}/s` : "Click to inspect Skills & Supports",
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

      const ovHeaderTitle = hasCharNow
        ? `${activeClsLbl} · Lv ${effLvl}`
        : (onbClsLbl ? `${onbClsLbl} · Freeform` : "No character imported yet");
      const ovHeaderSub = hasLoadedCharData
        ? `${clearSkillLabel}${ctx.state.currentZone ? ` · ${ctx.state.currentZone}` : ""}`
        : (hasCharNow
          ? `No gear imported yet${ctx.state.currentZone ? ` · ${ctx.state.currentZone}` : ""}`
          : (ctx.state.currentZone ? `${ctx.state.currentZone} · Import PoB2 or press F6` : "Import a build, browse starters, or press F6 in PoE 2"));

      vitalsEl.innerHTML = `
        <div class="ov-cmd-header">
          <div class="ov-cmd-title-group">
            <span class="ov-cmd-title">${ctx.escHtml(ovHeaderTitle)}</span>
            <span class="dim" style="font-size:11.5px;">${ctx.escHtml(ovHeaderSub)}</span>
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
            <button id="ovRunFullPobSimBtn" type="button" class="btn btn-sm btn-ghost" title="Refresh embedded Path of Building 2 calculations" aria-label="Refresh PoB2">${ctx.ico("refresh")}</button>
          </div>
        </div>

        <div class="ov-vitals-grid num">
          <div class="ov-vital-card" tabindex="0" role="button" data-diag-tab="skills" title="${ctx.escHtml(clearSubTxt)}">
            <div class="ov-vital-lbl">${ctx.escHtml(mainDpsLabel)}</div>
            <div class="ov-vital-val is-gold">${ctx.escHtml(hasLoadedCharData ? clearDpsTxt : "—")}</div>
            <div class="ov-vital-sub">${hasLoadedCharData ? (bossInfo && bossInfo.dps > 0 ? `Boss: ${ctx.escHtml(bossValTxt)}` : ctx.escHtml(clearSkillLabel)) : "Import PoB2 or F6 Sweep"}</div>
          </div>

          <div class="ov-vital-card" tabindex="0" role="button" data-diag-tab="gear" title="${ctx.escHtml(worstHitTxt)}">
            <div class="ov-vital-lbl">Effective HP</div>
            <div class="ov-vital-val is-cyan">${ctx.escHtml(hasLoadedCharData ? ehpValTxt : "—")}</div>
            <div class="ov-vital-sub">${ctx.escHtml(hasLoadedCharData ? lifePoolStr : "No gear scanned yet")}</div>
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
            <div class="ov-vital-val" style="font-size:15px;color:${hasLoadedCharData ? (isDraining ? "var(--crimson-bright)" : "var(--sage-bright)") : "var(--muted)"};">${hasLoadedCharData ? (isDraining ? `OOM @ ${oomSecLabel}` : (burnRate > 0 ? `${manaNet >= 0 ? "+" : ""}${manaNet.toFixed(1)}/s` : `${m ? ctx.fmtPobInt(m.mana || 0) : "—"} Mana`)) : "—"}</div>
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
              <button type="button" class="ov-check-chip ${ci.tone}" data-diag-tab="${ctx.escHtml(ci.navTab)}" title="${ctx.escHtml(ci.tip)}">
                <span>${ci.ok ? ctx.ico("check") : ctx.ico("warn")}</span>
                <span>${ctx.escHtml(ci.label)}</span>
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
          if (dest) ctx.setTab(dest);
        };
        card.onclick = go;
        card.onkeydown = (ev) => { if (ev.key === "Enter" || ev.key === " ") { ev.preventDefault(); go(); } };
      });
      const ovImpBtn = document.getElementById("ovImportBuildBtn");
      if (ovImpBtn) ovImpBtn.onclick = () => ctx.openSyncCenter(true, true);
      const ovExpBtn = document.getElementById("ovExportPobBtn");
      if (ovExpBtn) ovExpBtn.onclick = (e) => ctx.exportCurrentBuildToPob(e.currentTarget);
      const ovZeroSt = document.getElementById("ovZeroStartersBtn");
      if (ovZeroSt) ovZeroSt.onclick = () => ctx.openStarterBrowser({ className: hasCharNow ? activeClsLbl : (onbClsLbl || "All") });
      const ovZeroImp = document.getElementById("ovZeroImportBtn");
      if (ovZeroImp) ovZeroImp.onclick = () => ctx.openSyncCenter(true, true);
      const ovZeroSw = document.getElementById("ovZeroSweepBtn");
      if (ovZeroSw) ovZeroSw.onclick = () => { const tb = document.getElementById("toggleScanModeBtn"); if (tb) tb.click(); };
      const runSimBtn = document.getElementById("ovRunFullPobSimBtn");
      if (runSimBtn) {
        runSimBtn.onclick = async () => {
          runSimBtn.disabled = true;
          try {
            await ctx.pollPobCharacterSheet(true);
            ctx.ensurePobSlotAdvisor(true);
            ctx.ensurePobNodePower(true);
            ctx.showToast("Refreshed Path of Building 2 calculations!");
          } finally {
            runSimBtn.disabled = false;
          }
        };
      }

      // 2b. Unified Target Build Progress Strip & Multi-Stage Switcher (#overviewTargetStrip)
      const targetStripEl = document.getElementById("overviewTargetStrip");
      if (targetStripEl) {
        const showTargetStrip = ctx.hasCustomTargetBuild() || ctx.isCustomGuidePackActive();
        const charOverviewStageHtml = ctx.stageSwitcherMod
          ? ctx.stageSwitcherMod.renderCharacterHtml(ctx, { kind: "spec", fallbackAny: true, label: "My Stage", compact: true })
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
                <span>${ctx.escHtml((pobImport && (pobImport.specTitle || pobImport.ascendClassName || pobImport.className)) || ctx.getActiveClassLabel())}</span>
              </div>
              <div style="display:flex;align-items:center;gap:6px;flex-wrap:wrap;">
                ${charOverviewStageHtml}
              </div>
            </div>
          `;
          if (ctx.stageSwitcherMod) ctx.stageSwitcherMod.wire(targetStripEl, ctx);
        } else {
          const ovIntel = ctx.getActiveTargetIntel();
          const ovAttrSwaps = ctx.computeTargetAttrMismatches("main");

          // Tree gap summary
          let treeMatched = 0, treeTotal = 0, treeRefunds = 0;
          if (ctx.hasCustomTargetBuild()) {
            const td = ctx.computeUniversalTargetDiff("main");
            treeMatched = td ? td.matched.length : 0;
            treeTotal = td ? (td.matched.length + td.remaining.length) : 0;
            treeRefunds = td ? td.refunds.length : 0;
          } else if (hasPobImport && ctx.isPobImportMatchingActiveGuide()) {
            const gd = ctx.computeGuidePackDiff("main");
            treeMatched = gd ? gd.matched.length : 0;
            treeTotal = gd ? Math.max(gd.totalTarget || 0, gd.matched.length + gd.remaining.length) : ctx.getMainTargetCount();
            treeRefunds = gd ? gd.refunds.length : 0;
          } else {
            treeMatched = ctx.getAllocatedCount();
            treeTotal = ctx.getMainTargetCount();
          }
          const treePct = treeTotal > 0 ? Math.min(100, Math.round((treeMatched / treeTotal) * 100)) : 0;
          const treeSubParts = [];
          if (treeRefunds > 0) treeSubParts.push(`${treeRefunds} refund${treeRefunds === 1 ? "" : "s"}`);
          if (ovAttrSwaps.length > 0) treeSubParts.push(`${ovAttrSwaps.length} attr swap${ovAttrSwaps.length === 1 ? "" : "s"}`);
          if (!treeSubParts.length) treeSubParts.push(treeTotal > 0 && treeMatched >= treeTotal ? "On target" : `${Math.max(0, treeTotal - treeMatched)} pts left`);

          // Gems gap summary
          const gemStats = ctx.computeTargetGemsOverviewStats();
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
          const eqAnointOv = ctx.getEquippedAmuletAnoint();
          const tgtAnointOv = ovIntel.targetAnoint || "";
          const anointIsMatched = Boolean(tgtAnointOv && eqAnointOv && eqAnointOv.toLowerCase() === tgtAnointOv.toLowerCase());
          const eqGearMap = ctx.getEffectiveGearMap();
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

          const ovStageSelectHtml = ctx.stageSwitcherMod
            ? ctx.stageSwitcherMod.renderTargetHtml(ctx, { kind: "spec", fallbackAny: true, compact: true })
            : "";
          const ovNotesBtnHtml = (ovIntel.notes && ovIntel.notes.trim().length > 0)
            ? `<button id="ovTargetNotesBtn" type="button" class="btn btn-sm btn-ghost" title="Read target build notes">Notes</button>`
            : "";

          targetStripEl.style.display = "flex";
          targetStripEl.innerHTML = `
            <div class="ov-target-strip-hdr">
              <div class="ov-target-strip-title">
                <span class="pill pill-pink pill-xs">Target Gap</span>
                <span>${ctx.escHtml(ovIntel.sourceLabel || "Active Target Build")}</span>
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
                <div class="ov-target-metric-sub">${ctx.escHtml(treeSubParts.join(" · "))}</div>
              </button>
              <button type="button" class="ov-target-metric" data-ov-gap-tab="skills">
                <div class="ov-target-metric-top">
                  <span class="ov-target-metric-kicker">Gems</span>
                  <span class="pill ${gemPillCls} pill-xs num">${gemStats ? `${gemStats.matchedSkills}/${gemStats.totalTargetSkills}` : "View"}</span>
                </div>
                <div class="ov-target-metric-val">${ctx.escHtml(gemValTxt)}</div>
                <div class="ov-target-metric-sub">${ctx.escHtml(gemSubTxt)}</div>
              </button>
              <button type="button" class="ov-target-metric" data-ov-gap-tab="gear">
                <div class="ov-target-metric-top">
                  <span class="ov-target-metric-kicker">Gear / Anoint</span>
                  <span class="pill ${gearPillCls} pill-xs">${anointIsMatched ? "Matched" : (tgtAnointOv ? "Anoint" : "Blueprints")}</span>
                </div>
                <div class="ov-target-metric-val" style="color:${anointIsMatched ? "var(--sage-bright)" : "var(--gold-bright)"};">${ctx.escHtml(gearValTxt)}</div>
                <div class="ov-target-metric-sub">${ctx.escHtml(gearSubParts.join(" · "))}</div>
              </button>
            </div>
          `;
          targetStripEl.querySelectorAll("[data-ov-gap-tab]").forEach(btn => {
            btn.onclick = () => {
              const dest = btn.dataset.ovGapTab;
              if (dest) ctx.setTab(dest);
            };
          });
          if (ctx.stageSwitcherMod) ctx.stageSwitcherMod.wire(targetStripEl, ctx);
          const ovNtBtn = document.getElementById("ovTargetNotesBtn");
          if (ovNtBtn) ovNtBtn.onclick = () => ctx.openBuildNotesModal();
        }
      }

      // 3. "Your Next 3 Moves" Trio (#overviewMoves)
      const movesSub = document.getElementById("overviewMovesSub");
      if (movesSub) {
        movesSub.textContent = hasCharNow
          ? `${activeClsLbl} · Lv ${effLvl}${ctx.state.currentZone ? ` · ${ctx.state.currentZone}` : ""}`
          : (onbClsLbl
            ? `${onbClsLbl} · Freeform${ctx.state.currentZone ? ` · ${ctx.state.currentZone}` : ""}`
            : `Prioritized live from Path of Building 2 & Client.txt${ctx.state.currentZone ? ` · ${ctx.state.currentZone}` : ""}`);
      }

      // --- Move Card 1: Next Passive ---
      const pts = ctx.getTotalEarnedPoints();
      const allocCnt = ctx.getAllocatedCount();
      const unspentPts = Math.max(0, pts.total - allocCnt);
      const mainSteps = ctx.MAIN_TREE_STEPS;
      let move1Html = "";
      let activeStepForDone = null;
      if (ctx.hasCustomTargetBuild()) {
        const td = ctx.computeUniversalTargetDiff("main");
        const totT = td ? (td.matched.length + td.remaining.length) : 0;
        const pctT = totT > 0 ? Math.round((td.matched.length / totT) * 100) : 0;
        const tb = ctx.targetBuildState;
        const tTitle = tb.specTitle || tb.ascendClassName || tb.className || "Target Build";
        move1Html = `
          <div class="move-card ${td && td.refunds.length ? "move-warn" : ""}">
            <div class="move-top">
              <span class="move-kicker">1 · Passive Tree</span>
              <span class="pill ${td && td.refunds.length ? "pill-red" : "pill-pink"} pill-xs num">${td && td.refunds.length ? `${td.refunds.length} to refund` : `${pctT}% target match`}</span>
            </div>
            <div class="move-title">${ctx.escHtml(td && td.refunds.length ? `Refund ${td.refunds.length} Off-Target Node${td.refunds.length > 1 ? "s" : ""}` : `${tTitle} (${td ? td.remaining.length : 0} left)`)}</div>
            <div class="move-body">
              <b>${td ? td.matched.length : 0} / ${totT}</b> nodes matched on your tree${td && td.refunds.length ? ` — <b style="color:#fca5a5;">${td.refunds.length} Red refund${td.refunds.length > 1 ? "s" : ""}</b> at The Hooded One` : ""}. Open the tree to follow the <b style="color:#ecc4d7;">Rose target path</b>.
            </div>
            <div class="move-actions">
              <button id="ovOpenTreeBtn" type="button" class="btn btn-sm btn-brass">Open Target Tree →</button>
              <button id="ovOpenTreePowerBtn" type="button" class="btn btn-sm btn-ghost">Optimize</button>
            </div>
          </div>
        `;
      } else if (hasPobImport && ctx.isPobImportMatchingActiveGuide()) {
        const gd = ctx.computeGuidePackDiff("main");
        const curStep = ctx.getCurrentActiveStep("main");
        const totG = gd ? Math.max(1, gd.totalTarget || (gd.matched.length + gd.remaining.length)) : ctx.getMainTargetCount();
        const pctG = gd ? Math.min(100, Math.round((gd.matched.length / totG) * 100)) : 0;
        const refCnt = gd ? gd.refunds.length : 0;
        const stepLabel = curStep && mainSteps.length ? `Step ${curStep.idx}/${mainSteps.length}` : "Guide";
        move1Html = `
          <div class="move-card ${refCnt ? "move-warn" : (gd && gd.remaining.length === 0 ? "move-good" : "")}">
            <div class="move-top">
              <span class="move-kicker">1 · Guide Passive Tree</span>
              <span class="pill ${refCnt ? "pill-red" : "pill-pink"} pill-xs num">${refCnt ? `${refCnt} to refund` : `${pctG}% · ${stepLabel}`}</span>
            </div>
            <div class="move-title">${ctx.escHtml(refCnt ? `Refund ${refCnt} Off-Guide Node${refCnt > 1 ? "s" : ""}` : (curStep ? `Next: ${curStep.title}` : "Guide Tree Complete"))}</div>
            <div class="move-body">
              <b>${gd ? gd.matched.length : 0} / ${totG}</b> guide nodes matched${refCnt ? ` — <b style="color:#fca5a5;">${refCnt} Red refund${refCnt > 1 ? "s" : ""}</b> at The Hooded One` : ""}${curStep ? `. Next step: <b>${ctx.escHtml(curStep.title)}</b> (${ctx.escHtml(curStep.benefit || curStep.hint || "")})` : ""}.
            </div>
            <div class="move-actions">
              <button id="ovOpenTreeBtn" type="button" class="btn btn-sm btn-brass">Open Guide Tree →</button>
              <button id="ovOpenTreePowerBtn" type="button" class="btn btn-sm btn-ghost">Optimize</button>
            </div>
          </div>
        `;
      } else if (ctx.hasActiveTreeGuide() && !hasPobImport) {
        const curStep = ctx.getCurrentActiveStep("main");
        activeStepForDone = curStep || null;
        const nextOrd = ctx.getNextUnallocatedOrders(1)[0];
        const nextNode = nextOrd ? ctx.treeState.mainNodes.find(n => n.build && !n.build.isAsc && n.build.weaponSet === 0 && n.build.order === nextOrd) : null;
        const canSyncLv = (pts.total - allocCnt) >= 2;
        const allTreeDone = allocCnt >= ctx.getMainTargetCount() && ctx.getMainTargetCount() > 0;
        const stepLabel = curStep && mainSteps.length ? `Step ${curStep.idx} of ${mainSteps.length}` : "Route";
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
              <span class="pill ${unspentPts > 0 ? "pill-green" : "pill-xs"} pill-xs num">${allTreeDone ? `${ctx.ico("check")} Complete` : `${unspentPts} ready · ${stepLabel}`}</span>
            </div>
            <div class="move-title">${ctx.escHtml(allTreeDone ? "Main Passive Tree Complete" : (nextNode ? nextNode.name : (curStep ? curStep.title : "Open Passive Tree")))}</div>
            <div class="move-body">
              ${curStep ? `<b>${ctx.escHtml(curStep.title)}</b> — ${ctx.escHtml(stepSummary)}${ctx.escHtml(attrNote)}` : "Follow the guided passive tree steps."}
            </div>
            <div class="move-actions">
              ${canSyncLv ? `<button id="ovSyncTreeBtn" type="button" class="btn btn-sm btn-brass">Sync Tree to Lv ${ctx.state.level}</button>` : ""}
              ${!allTreeDone && curStep ? `<button id="ovMarkStepBtn" type="button" class="btn btn-sm btn-green">Mark Step Done</button>` : ""}
              <button id="ovOpenTreeBtn" type="button" class="btn btn-sm btn-ghost">Open Tree →</button>
            </div>
          </div>
        `;
      } else {
        const npNodes = ctx.pobNodePowerNodes;
        const topNp = (Array.isArray(npNodes) && npNodes.length) ? npNodes[0] : null;
        const nodeCount = hasPobImport ? pobImport.nodes.size : Number((sheet && sheet.allocatedPassives) || 0);
        move1Html = `
          <div class="move-card">
            <div class="move-top">
              <span class="move-kicker">1 · Passive Tree</span>
              <span class="pill pill-blue pill-xs num">${nodeCount} nodes</span>
            </div>
            <div class="move-title">${ctx.escHtml(topNp ? `Best Next Node: ${topNp.name}` : (hasCharNow ? `${activeClsLbl} Passive Tree` : (onbClsLbl ? `${onbClsLbl} Passive Tree` : "Passive Tree")))}</div>
            <div class="move-body">
              ${topNp
                ? `<b>${ctx.fmtPobPct(topNp.clearDpsPct)} ${ctx.pobNodePowerIsMinion ? "Minion DPS" : "DPS"} · ${ctx.fmtPobPct(topNp.ehpPct)} eHP</b> (${Math.max(1, Number(topNp.hops || 1))} pt${Number(topNp.hops || 1) > 1 ? "s" : ""}). Open <b>Optimize</b> to see best next nodes &amp; refund candidates, or set a <b>Target Build</b>.`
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
      const isSpellCaster = /sorceress|stormweaver|chronomancer|disciple of varashta|witch|infernalist|blood mage|abyssal lich|\blich\b/i.test(ctx.getActiveClassLabel());
      const severeManaStarve = Boolean(manaInfo && manaInfo.starving && (!isSpellCaster || (oomSecRaw !== null && oomSecRaw < 6.0) || manaInfo.net < -35));
      const roadmap = ctx.LEVEL_UPGRADE_ROADMAP;
      if (severeManaStarve) {
        const swapTier = effLvl >= 45 ? "Efficiency II" : "Efficiency I";
        const swapPct = effLvl >= 45 ? "-40%" : "-30%";
        const ovGroups = Array.isArray(ctx.pobSkillsDraft) ? ctx.pobSkillsDraft : ((sheet && Array.isArray(sheet.skills)) ? sheet.skills : []);
        const ovClearIdx = ctx.findPrimaryClearSkillGroupIndex(ovGroups);
        const ovClearGrp = ovClearIdx >= 0 ? ovGroups[ovClearIdx] : ovGroups[0];
        const ovClearGems = (ovClearGrp && Array.isArray(ovClearGrp.gems)) ? ovClearGrp.gems : [];
        const ovHasEleArm = ovClearGems.some((gm, idx) => idx > 0 && /elemental armament|elemental confluence|primal armament/i.test(gm.name || ""));
        const ovHasEff1 = ovClearGems.some((gm, idx) => idx > 0 && /^efficiency\s+i$/i.test((gm.name || "").trim()));
        const ovHasEff2 = ovClearGems.some((gm, idx) => idx > 0 && /^efficiency\s+ii$/i.test((gm.name || "").trim()));
        const canShowOvSwapBtn = !ovHasEff2 && (ovHasEleArm || (ovHasEff1 && effLvl >= 45));
        const ovSwapBody = ovHasEleArm
          ? `Swap Elemental Armament in-place for <b>${ctx.escHtml(swapTier)} (${swapPct} cost)</b>!`
          : (ovHasEff1 && effLvl >= 45
            ? `Upgrade Efficiency I to <b>Efficiency II (-40% cost)</b> on <b>${ctx.escHtml(clearSkillLabel)}</b>!`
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
              <b>${ctx.escHtml(clearSkillLabel)}</b> burns <b>${manaInfo.burn.toFixed(1)}/s</b> vs <b>${manaInfo.rec.toFixed(1)}/s</b> passive recovery. ${ovSwapBody}
            </div>
            <div class="move-actions">
              ${canShowOvSwapBtn ? `<button id="ovSwapEffBtn" type="button" class="btn btn-sm btn-brass" data-tier="${ctx.escHtml(swapTier)}">${ctx.escHtml(ovSwapBtnLabel)}</button>` : ""}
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
      } else if ((arcMerc || ctx.isCustomGuidePackActive()) && roadmap.length > 0) {
        const eqGemSetOv = ctx.getEquippedGemNameSet();
        for (const tier of roadmap) {
          if (effLvl >= tier.minLvl) {
            for (const it of tier.items) {
              if (!ctx.state.checkedUpgrades[it.id] && !ctx.isRoadmapItemAutoDone(it, eqGemSetOv)) {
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
                <span class="pill pill-amber pill-xs">${ctx.escHtml(dueUpgradeItem.tierLabel)}</span>
              </div>
              <div class="move-title">${ctx.escHtml(dueUpgradeItem.head)}</div>
              <div class="move-body">${ctx.escHtml(dueUpgradeItem.note)}</div>
              <div class="move-actions">
                <button id="ovMarkGemDoneBtn" type="button" class="btn btn-sm btn-green" data-upid="${ctx.escHtml(dueUpgradeItem.id)}">${ctx.ico("check")} Mark Done</button>
                <button id="ovOpenSkillsBtn" type="button" class="btn btn-sm btn-ghost">Open Gems →</button>
              </div>
            </div>
          `;
        } else {
          const nextTier = roadmap.find(t => t.minLvl > effLvl);
          const nextHead = nextTier && Array.isArray(nextTier.items) && nextTier.items[0] && nextTier.items[0].head
            ? ` — ${nextTier.items[0].head}`
            : "";
          const activeGuideTitle = (ctx.activeGuidePack && ctx.activeGuidePack.name) ? ctx.activeGuidePack.name : "ARC Overdrive v2.0";
          move2Html = `
            <div class="move-card move-good">
              <div class="move-top">
                <span class="move-kicker">2 · Skills &amp; Gems</span>
                <span class="pill pill-green pill-xs">${ctx.ico("check")} Caught Up</span>
              </div>
              <div class="move-title">${ctx.escHtml(nextTier ? `Next Milestone: ${nextTier.label}` : "All Gem Milestones Done")}</div>
              <div class="move-body">${ctx.escHtml(nextTier ? `${nextTier.title || nextTier.label}${nextHead}` : `Your ${activeGuideTitle} gem setup is fully caught up!`)}</div>
              <div class="move-actions">
                <button id="ovOpenSkillsBtn" type="button" class="btn btn-sm btn-ghost">Open Gems →</button>
              </div>
            </div>
          `;
        }
      } else {
        const grpCount = Array.isArray(ctx.pobSkillsDraft) ? ctx.pobSkillsDraft.length : ((sheet && Array.isArray(sheet.skills)) ? sheet.skills.length : 0);
        move2Html = `
          <div class="move-card">
            <div class="move-top">
              <span class="move-kicker">2 · Skills &amp; Sustain</span>
              <span class="pill pill-blue pill-xs num">${grpCount} groups</span>
            </div>
            <div class="move-title">${ctx.escHtml(clearSkillLabel)}</div>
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
      const slotAdvisor = ctx.pobSlotAdvisor;
      const topSlot = (slotAdvisor && Array.isArray(slotAdvisor.slots) && slotAdvisor.slots[0]) ? slotAdvisor.slots[0] : null;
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
              <span class="pill pill-red pill-xs">#1 ${ctx.escHtml(slLabel)}</span>
            </div>
            <div class="move-title">Upgrade ${ctx.escHtml(slLabel)}</div>
            <div class="move-body">
              ${ctx.escHtml(reasonTxt)}
              ${gearCallouts.length ? `<div style="margin-top:5px;color:var(--gold-bright);font-weight:600;font-size:11px;">${ctx.ico("warn")} ${ctx.escHtml(gearCallouts.join(" · "))}</div>` : ""}
            </div>
            <div class="move-actions">
              <button id="ovScanMarketSlotBtn" type="button" class="btn btn-sm btn-brass" data-slot="${ctx.escHtml(slLabel)}">Scan Market</button>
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
              <span class="pill pill-xs">${ctx.pobSlotAdvisorLoadingKey ? "Analyzing…" : `${sum.equippedCount} slots`}</span>
            </div>
            <div class="move-title">${ctx.escHtml(uncappedList.length ? "Cap Elemental Resistances" : (emptyRuneCnt > 0 ? "Socket Empty Runes" : "Inspect Gear Upgrades"))}</div>
            <div class="move-body">
              ${gearCallouts.length ? `<b style="color:var(--gold-bright);">${ctx.escHtml(gearCallouts.join(" · "))}</b>. ` : ""}Open Gear &amp; Trade to run a live PoB2-ranked Trade 2 Market Scan.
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
      if (ovSyncBtn) ovSyncBtn.onclick = (e) => ctx.syncTreeToLevel(e.currentTarget);
      const ovMarkStepBtn = document.getElementById("ovMarkStepBtn");
      if (ovMarkStepBtn && activeStepForDone) {
        ovMarkStepBtn.onclick = () => {
          const st = activeStepForDone;
          const s = ctx.getAllocatedOrderSet();
          for (let o = st.start; o <= st.end; o++) s.add(o);
          ctx.setAllocatedOrderSet(s);
          ctx.saveState();
          ctx.renderAll();
          if (typeof ctx.persistPobImportNodes === "function" && ctx.isLocalBridge) {
            Promise.resolve(ctx.persistPobImportNodes()).finally(() => {
              ctx.syncHud();
              ctx.schedulePobResync(140);
            });
          } else {
            ctx.syncHud();
            ctx.schedulePobResync(220);
          }
          ctx.showToast(`Completed Step ${st.idx}: ${st.title}`);
        };
      }
      const ovTreeBtn = document.getElementById("ovOpenTreeBtn");
      if (ovTreeBtn) ovTreeBtn.onclick = () => ctx.setTab("tree");
      const ovTreePwrBtn = document.getElementById("ovOpenTreePowerBtn");
      if (ovTreePwrBtn) ovTreePwrBtn.onclick = () => { ctx.setTab("tree"); ctx.setInspectorTab("power"); };
      const ovSwapBtn = document.getElementById("ovSwapEffBtn");
      if (ovSwapBtn) ovSwapBtn.onclick = () => ctx.swapEleArmamentToEfficiency(ovSwapBtn.dataset.tier || null);
      const ovMarkGemBtn = document.getElementById("ovMarkGemDoneBtn");
      if (ovMarkGemBtn) {
        ovMarkGemBtn.onclick = () => {
          ctx.state.checkedUpgrades[ovMarkGemBtn.dataset.upid] = true;
          ctx.saveState();
          ctx.renderAll();
          ctx.showToast("Marked gem upgrade done!");
        };
      }
      const ovSkillsBtn = document.getElementById("ovOpenSkillsBtn");
      if (ovSkillsBtn) ovSkillsBtn.onclick = () => ctx.setTab("skills");
      const ovGearBtn = document.getElementById("ovOpenGearBtn");
      if (ovGearBtn) ovGearBtn.onclick = () => ctx.setTab("gear");
      const ovSweepBtn = document.getElementById("ovStartSweepCardBtn");
      if (ovSweepBtn) ovSweepBtn.onclick = () => { const tb = document.getElementById("toggleScanModeBtn"); if (tb) tb.click(); };
      const ovScanSlotBtn = document.getElementById("ovScanMarketSlotBtn");
      if (ovScanSlotBtn) {
        ovScanSlotBtn.onclick = () => {
          const sl = ovScanSlotBtn.dataset.slot;
          ctx.state.advisorView = "market";
          if (sl) ctx.setMarketScanSlot(sl);
          ctx.saveState();
          ctx.setTab("gear");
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
          ctx.state.advisorView = "market";
          ctx.saveState();
          ctx.setTab("gear");
        };
      }

      // 4. Active Campaign Strip (< Lv 65) OR Endgame Waystone & Boss Readiness (>= Lv 65)
      const allBonuses = ctx.ACTS.flatMap(a => a.items);
      const remainingBonuses = allBonuses.filter(i => !ctx.state.checked[i.id]).length;
      const bonusesInnerHtml = `
        <div style="display:flex;align-items:center;justify-content:space-between;gap:6px;flex-wrap:wrap;margin-bottom:8px;">
          <div id="actFilterBar" class="act-filter-bar" style="display:flex;gap:4px;flex-wrap:wrap;"></div>
          <div style="display:flex;gap:4px;flex-wrap:wrap;align-items:center;">
            <button id="ovMarkZoneDoneBtn" type="button" class="btn btn-sm btn-green" title="Mark bonuses in your current zone done (F7)">F7 Zone Done</button>
            <button id="hideDoneToggle" type="button" class="btn btn-sm btn-ghost">${ctx.state.hideDone ? "Show Checked" : "Hide Checked"}</button>
            <button id="resetChecks" type="button" class="btn btn-sm btn-ghost">Reset</button>
          </div>
        </div>
        <div id="actsContainer" style="display:flex;flex-direction:column;gap:8px;max-height:285px;overflow-y:auto;padding-right:2px;"></div>
      `;

      if (effLvl < 65) {
        const zl = (ctx.state.currentZone || "").toLowerCase();
        const zoneGps = ctx.ZONE_GPS;
        const gps = overviewZoneOverrideKey
          ? zoneGps.find(z => z.key === overviewZoneOverrideKey)
          : (ctx.isTownZone(zl) ? null : zoneGps.find(z => ctx.zoneMatches(zl, z.key)));
        const rx = ctx.getClassAwareVendorRegex();
        const guidePack = ctx.activeGuidePack;
        campEl.innerHTML = `
          <div class="campaign-split">
            <div class="card">
              <div class="card-hdr">
                <div class="hdr-left">
                  <span class="card-title">Active Zone GPS</span>
                  <span class="pill pill-blue pill-xs">${ctx.escHtml(gps ? gps.name : (ctx.state.currentZone || "In Town / Waiting"))}</span>
                </div>
                <div class="hdr-actions">
                  <button id="quickCopyRegexBtn" type="button" class="btn btn-sm btn-brass" title="${ctx.escHtml(rx.label)}">Copy Vendor Regex (F10)</button>
                  <select id="gpsManualSelect" class="pob-cfg-select" aria-label="Jump to campaign zone" style="max-width:155px;">
                    <option value="">Jump to Zone…</option>
                    ${zoneGps.map(z => `<option value="${ctx.escHtml(z.key)}" ${overviewZoneOverrideKey === z.key ? "selected" : ""}>${ctx.escHtml(z.name)}</option>`).join("")}
                  </select>
                </div>
              </div>
              ${gps ? `
                <div style="display:flex;flex-direction:column;gap:7px;">
                  <div class="subbox"><div style="font-weight:600;color:var(--blue);margin-bottom:2px;">Objective</div><div class="muted" style="font-size:12px;">${ctx.escHtml(gps.goal)}</div></div>
                  <div class="subbox"><div style="font-weight:600;color:var(--text);margin-bottom:2px;">Next Exit</div><div class="muted" style="font-size:12px;">${ctx.escHtml(gps.next)}</div></div>
                  <div class="subbox"><div style="font-weight:600;color:var(--red);margin-bottom:2px;">Boss: ${ctx.escHtml(gps.boss)}</div><div class="muted" style="font-size:12px;">${ctx.escHtml(gps.counter)}</div></div>
                  ${(guidePack && guidePack.zoneTipOverrides && guidePack.zoneTipOverrides[gps.key])
                    ? `<div class="subbox" style="border-color:var(--border-brass);"><div style="font-weight:600;color:var(--gold-bright);margin-bottom:2px;">Guide Tip</div><div class="muted" style="font-size:12px;">${ctx.formatSafeGuideText(guidePack.zoneTipOverrides[gps.key])}</div></div>` : ""}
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
        if (qBtn) qBtn.onclick = () => ctx.copyText(rx.str, `Copied ${rx.label}!`);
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
        const wsProf = ctx.waystoneMod ? ctx.waystoneMod.getProfile() : null;
        const wsCompiled = wsProf && wsProf.waystoneRegex ? wsProf.waystoneRegex : null;
        const waystoneRx = (wsCompiled && wsCompiled.part1)
          ? wsCompiled.part1
          : ctx.NEUTRAL_WAYSTONE_FALLBACK_REGEX;
        const topBricks = wsProf && Array.isArray(wsProf.mods)
          ? wsProf.mods.filter(x => x.effectiveTier === "brick").slice(0, 3)
          : [];
        const wsOk = Boolean(wsCompiled && wsCompiled.part1);
        const endgameChecksPassed = [hitOk, msOk, wsOk].filter(Boolean).length;
        const roi = ctx.roiMod ? ctx.roiMod.getSessionData() : null;
        const divPrice = ctx.liveDivinePrice;
        const divRateTxt = divPrice ? `1 Div = ${Math.round(divPrice)} Ex` : "1 Div = — Ex";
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
                <button id="ovCopyWaystoneRxBtn" type="button" class="btn btn-sm btn-brass" title="${ctx.escHtml(waystoneRx)}">Copy Safe Waystone Regex${wsCompiled ? ` (${wsCompiled.charCount}/${wsCompiled.budget})` : ""}</button>
                <button id="ovTuneWaystoneModsBtn" type="button" class="btn btn-sm btn-ghost">${ctx.ico("gear")} Tune Mods</button>
                <button id="ovCopyEndgameVendorBtn" type="button" class="btn btn-sm btn-ghost">Vendor Regex (F10)</button>
              </div>
            </div>
            ${topBricks.length ? `<div style="display:flex;align-items:center;gap:6px;flex-wrap:wrap;margin-bottom:9px;font-size:11px;">
              <span class="dim" style="font-weight:600;">Top PoB2 Lethal Mods:</span>
              ${topBricks.map(bm => `<span class="pill pill-red pill-xs" title="${ctx.escHtml(bm.reason)}">${ctx.ico("x")} ${ctx.escHtml(bm.label)}</span>`).join("")}
            </div>` : ""}
            <div class="endgame-readiness-grid">
              <div class="subbox" style="border-color:${hitOk ? "rgba(52, 211, 153, 0.36)" : "var(--border-brass)"};">
                <div style="font-weight:700;color:${hitOk ? "var(--sage)" : "var(--gold-bright)"};">${hitOk ? ctx.ico("check") : ctx.ico("warn")} Worst Max Hit</div>
                <div class="muted num" style="font-size:11.5px;margin-top:2px;">${m && hasLoadedCharData ? `${m.worstMaxHitType} ${ctx.fmtPobNum(hitVal)} (Target ${ctx.fmtPobNum(hitTarget)}+)` : "Load character to compute"}</div>
              </div>
              <div class="subbox" style="border-color:${msOk ? "rgba(52, 211, 153, 0.36)" : "var(--border-brass)"};">
                <div style="font-weight:700;color:${msOk ? "var(--sage)" : "var(--gold-bright)"};">${msOk ? ctx.ico("check") : ctx.ico("warn")} Movement Speed</div>
                <div class="muted num" style="font-size:11.5px;margin-top:2px;">${hasLoadedCharData ? `${msVal >= 0 ? `+${msVal}%` : `${msVal}%`} (Target: +20–35% Boots)` : "Load gear to compute"}</div>
              </div>
              <div class="subbox" style="border-color:${wsOk ? "rgba(52, 211, 153, 0.36)" : "var(--border-brass)"};">
                <div style="font-weight:700;color:${wsOk ? "var(--sage)" : "var(--gold-bright)"};">${wsOk ? ctx.ico("check") : ctx.ico("warn")} Waystone Danger Filter</div>
                <div class="muted num" style="font-size:11.5px;margin-top:2px;">${topBricks.length ? `${topBricks.length} lethal mod${topBricks.length === 1 ? "" : "s"} blocked (${wsCompiled ? `${wsCompiled.charCount}/${wsCompiled.budget}c` : "50c"})` : "Safe regex compiled"}</div>
              </div>
            </div>

            <!-- Compact 1-line Economy & Map ROI Strip -->
            <div class="roi-strip-inline mt-10">
              <div class="num" style="font-size:11.5px;color:var(--text-2);">
                <b style="color:var(--gold-bright);">${ctx.escHtml(divRateTxt)}</b>
                <span class="dim"> · </span>
                <span>${ctx.escHtml(roiStripTxt)}</span>
              </div>
              <div style="display:flex;gap:5px;align-items:center;">
                <button id="ovOpenEconRatesBtn" type="button" class="btn btn-sm btn-ghost">Rates</button>
                <button id="ovOpenRoiLedgerBtn" type="button" class="btn btn-sm btn-ghost">Ledger</button>
              </div>
            </div>
          </div>

          <details id="ovEndgameBonusesDetails" class="clean-details mt-12"${overviewEndgameBonusesOpen ? " open" : ""}>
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
        const egBonDet = document.getElementById("ovEndgameBonusesDetails");
        if (egBonDet) {
          egBonDet.addEventListener("toggle", () => {
            overviewEndgameBonusesOpen = egBonDet.open;
          });
        }
        const wsRxBtn = document.getElementById("ovCopyWaystoneRxBtn");
        if (wsRxBtn) wsRxBtn.onclick = () => ctx.copyText(waystoneRx, "Copied Auto-PoB2 Safe Waystone Regex!");
        const tuneWsBtn = document.getElementById("ovTuneWaystoneModsBtn");
        if (tuneWsBtn) tuneWsBtn.onclick = () => {
          ctx.openToolsDrawer(true, "utilities");
          setTimeout(() => {
            const card = document.getElementById("waystoneRegexBuilderCard");
            if (card) card.scrollIntoView({ behavior: "smooth", block: "start" });
          }, 60);
        };
        const evBtn = document.getElementById("ovCopyEndgameVendorBtn");
        if (evBtn) evBtn.onclick = () => { const rx = ctx.getClassAwareVendorRegex(); ctx.copyText(rx.str, `Copied ${rx.label}!`); };
        const econBtn = document.getElementById("ovOpenEconRatesBtn");
        if (econBtn) econBtn.onclick = (ev) => {
          ev.stopPropagation();
          if (ctx.economyMod) ctx.economyMod.openEconomyPopover(!ctx.economyMod.isOpen());
        };
        const ledgerBtn = document.getElementById("ovOpenRoiLedgerBtn");
        if (ledgerBtn) ledgerBtn.onclick = () => {
          ctx.openToolsDrawer(true, "diag");
          setTimeout(() => {
            const card = document.getElementById("roiLedgerCard");
            if (card) card.scrollIntoView({ behavior: "smooth", block: "start" });
          }, 60);
        };
      }

      const markZoneBtn = document.getElementById("ovMarkZoneDoneBtn");
      if (markZoneBtn) {
        markZoneBtn.onclick = () => {
          const zl = (ctx.state.currentZone || "").toLowerCase();
          const addedIds = [];
          for (const a2 of ctx.ACTS) for (const it of a2.items) {
            if (!ctx.state.checked[it.id] && (it.matchZones || []).some(mz => ctx.zoneMatches(zl, mz))) {
              ctx.state.checked[it.id] = true;
              addedIds.push(it.id);
            }
          }
          if (addedIds.length > 0) {
            ctx.saveState();
            ctx.renderAll();
            if (ctx.isLocalBridge) {
              ctx.apiFetch("/api/bonuses", {
                method: "POST",
                headers: { "Content-Type": "application/json" },
                body: JSON.stringify({ add: addedIds })
              }).then(r => r.json()).then(res => {
                if (res && res.ok && typeof res.stateRev === "number") {
                  ctx.advanceServerStateRev(res.stateRev);
                  if (typeof ctx.resetHudPostCache === "function") ctx.resetHudPostCache();
                }
              }).catch(() => {});
            }
            ctx.syncHud();
            ctx.showToast(`Marked ${addedIds.length} bonus${addedIds.length === 1 ? "" : "es"} done in ${ctx.state.currentZone}!`);
          } else {
            ctx.showToast("No unchecked permanent bonus matches your current zone.");
          }
        };
      }

      renderActsAndTools();
    }

    return {
      renderOverview
    };
  };
})();
