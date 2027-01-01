/* ==========================================================================
   Omen — Overview Tab (User Guide, Patch Notes, Urgent Alerts & Utilities)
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
      const manaInfo = ctx.getManaSustainInfo(sheet);
      const spInfo = ctx.getStrictSpiritInfo(sheet);
      const pobImport = ctx.pobImportState;
      const hasPobImport = !!(pobImport && pobImport.nodes && pobImport.nodes.size > 0);

      // 1. 30-Second First-Run Onboarding Wizard (re-openable anytime from Sync Center)
      if (onbEl && ctx.onboardingWizardMod) {
        ctx.onboardingWizardMod.render(onbEl, { equippedCount: sum.equippedCount, hasPobImport });
      }

      // 2. Compact Home Header + Conditional Urgent Alerts (#overviewVitals)
      const fRes = m ? Math.round(m.fireRes) : sum.fireRes;
      const cRes = m ? Math.round(m.coldRes) : sum.coldRes;
      const lRes = m ? Math.round(m.lightRes) : sum.lightRes;
      const chRes = m ? Math.round(m.chaosRes) : sum.chaosRes;
      const minEleRes = Math.min(fRes, cRes, lRes);
      const clearSkillLabel = (sheet && sheet.clearSkillName) || (arcMerc ? "Galvanic Rounds" : "Main Skill");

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
      const weakestEleName = fRes <= cRes && fRes <= lRes ? "Fire" : (cRes <= lRes ? "Cold" : "Lightning");
      const pobLiveReady = Boolean(ctx.pobEngineStatus && ctx.pobEngineStatus.ready);

      const ovHeaderTitle = hasCharNow
        ? `${activeClsLbl} · Lv ${effLvl}`
        : (onbClsLbl ? `${onbClsLbl} · Freeform` : "Omen Companion Ready");
      const ovHeaderSub = hasLoadedCharData
        ? `${clearSkillLabel}${ctx.state.currentZone ? ` · ${ctx.state.currentZone}` : ""}`
        : (ctx.state.currentZone ? `${ctx.state.currentZone} · Load a starter build or press F6 in PoE 2` : "Load a starter build, import PoB2, or press F6 in PoE 2");

      const urgentIssues = [];
      if (hasLoadedCharData) {
        if (minEleRes < 75) {
          urgentIssues.push({
            label: `${weakestEleName} Res ${minEleRes}% / 75%`,
            tip: `Fire ${fRes}% · Cold ${cRes}% · Lightning ${lRes}% — click to fix in Gear & Trade`,
            navTab: "gear",
            tone: "is-bad"
          });
        }
        if (chRes < chaosReq) {
          urgentIssues.push({
            label: `Chaos Res ${chRes}% / ${chaosReq}%`,
            tip: "Chaos resistance below target — inspect Gear & Runes",
            navTab: "gear",
            tone: "is-warn"
          });
        }
        if (isDraining) {
          urgentIssues.push({
            label: `Mana OOM @ ${oomSecLabel} (${manaNet.toFixed(1)}/s)`,
            tip: `Burn ${burnRate.toFixed(1)}/s vs Recovery ${recRate.toFixed(1)}/s — inspect Skills & Supports`,
            navTab: "skills",
            tone: "is-bad"
          });
        }
        if (spInfo.overcap) {
          urgentIssues.push({
            label: `Spirit Overcap (${spInfo.used}/${spInfo.total})`,
            tip: "A Spirit buff is disabled — remove a Spirit multiplier support in Skills & Gems",
            navTab: "skills",
            tone: "is-bad"
          });
        }
        if (attrBad && m) {
          urgentIssues.push({
            label: `Missing Attr Req (${strV}/${m.reqStr} S · ${dexV}/${m.reqDex} D · ${intV}/${m.reqInt} I)`,
            tip: "Check travel attribute nodes in Passive Tree or Gear",
            navTab: "tree",
            tone: "is-bad"
          });
        }
        if (emptyRuneCntV > 0) {
          urgentIssues.push({
            label: `${emptyRuneCntV} Empty Rune Socket${emptyRuneCntV === 1 ? "" : "s"}`,
            tip: "Open Gear & Trade to socket free DPS or Resist Runes",
            navTab: "gear",
            tone: "is-warn"
          });
        }
      }

      vitalsEl.innerHTML = `
        <div class="ov-cmd-header">
          <div class="ov-cmd-title-group">
            <span class="ov-cmd-title">${ctx.escHtml(ovHeaderTitle)}</span>
            <span class="dim" style="font-size:11.5px;">${ctx.escHtml(ovHeaderSub)}</span>
          </div>
          <div style="display:flex;align-items:center;gap:6px;flex-wrap:wrap;">
            ${hasLoadedCharData
              ? `<span class="pill ${urgentIssues.length === 0 ? "pill-green" : "pill-amber"} pill-xs num">${urgentIssues.length === 0 ? "All Checks Clean" : `${urgentIssues.length} Alert${urgentIssues.length === 1 ? "" : "s"}`}</span>`
              : `<span class="pill pill-amber pill-xs">No Build Loaded</span>`}
            <span class="omen-badge-live" style="padding:3px 8px;font-size:10px;${pobLiveReady ? "" : "border-color:rgba(200,158,79,0.45);background:rgba(200,158,79,0.14);color:#e8c57b;"}">
              <span class="omen-live-dot" style="${pobLiveReady ? "" : "background:#c89e4f;box-shadow:0 0 8px rgba(200,158,79,0.75);"}"></span>${pobLiveReady ? "PoB2 LIVE" : "WARMING"}
            </span>
            <button id="ovZeroStartersBtn" type="button" class="btn btn-sm btn-brass" title="Browse 30 curated PoE 2 1.0.1 builds (all 20 bundled guides linked)">Browse Starters</button>
            <button id="ovImportBuildBtn" type="button" class="btn btn-sm btn-ghost" title="Import PoB2 code, URL, GGG JSON, or set a Target Build">Import / Sync</button>
            <button id="ovQuickSetupBtn" type="button" class="btn btn-sm btn-ghost" title="Re-open the 30-second Quick Setup Wizard">Quick Setup</button>
            <button id="ovExportPobBtn" type="button" class="btn btn-sm btn-ghost" title="Copy full Path of Building 2 Share Code">Export PoB2</button>
          </div>
        </div>

        ${urgentIssues.length > 0 ? `
          <div class="ov-checklist-bar ov-alerts-bar">
            <span class="dim" style="font-size:10.5px;font-weight:700;text-transform:uppercase;letter-spacing:0.05em;margin-right:2px;">Needs Attention:</span>
            ${urgentIssues.map(ci => `
              <button type="button" class="ov-check-chip ${ci.tone}" data-diag-tab="${ctx.escHtml(ci.navTab)}" title="${ctx.escHtml(ci.tip)}">
                <span>${ctx.ico("warn")}</span>
                <span>${ctx.escHtml(ci.label)}</span>
              </button>
            `).join("")}
          </div>
        ` : (!hasLoadedCharData ? `
          <div class="ov-zero-state-bar">
            <span><b style="color:var(--gold-bright);">Get Started in 30 Seconds:</b> pick a curated 1.0.1 starter, paste a PoB2 link, or press <b>F6</b> in PoE 2 to scan gear.</span>
            <div style="display:flex;gap:6px;flex-wrap:wrap;">
              <button id="ovZeroSweepBtn" type="button" class="btn btn-sm btn-green">Start F6 Sweep</button>
            </div>
          </div>
        ` : "")}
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
      const ovQuickBtn = document.getElementById("ovQuickSetupBtn");
      if (ovQuickBtn) ovQuickBtn.onclick = () => ctx.reopenOnboardingWizard();
      const ovZeroSw = document.getElementById("ovZeroSweepBtn");
      if (ovZeroSw) ovZeroSw.onclick = () => { const tb = document.getElementById("toggleScanModeBtn"); if (tb) tb.click(); };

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

      // 3. Quick User Guide + Recent Patch Notes (#overviewMoves)
      const movesSub = document.getElementById("overviewMovesSub");
      if (movesSub) {
        movesSub.textContent = "PoE 2 1.0.1 Companion · Click any workspace below or use keys 1–6";
      }

      movesEl.innerHTML = `
        <div class="card ov-home-card">
          <div class="card-hdr">
            <div class="hdr-left">
              <span class="card-title">Quick User Guide</span>
              <span class="pill pill-amber pill-xs">100% GGG ToS-Safe</span>
            </div>
            <span class="dim" style="font-size:11px;">Click a workflow to jump straight in</span>
          </div>

          <div class="ov-guide-list">
            <button type="button" class="ov-guide-row" data-ov-jump="tree">
              <span class="ov-guide-kbd">2</span>
              <div class="ov-guide-body">
                <div class="ov-guide-title">Passive Tree &amp; Target Path</div>
                <div class="ov-guide-desc">Follow Rose target paths &amp; Red refund markers, click <b>Sync to Lv</b>, or toggle <b>Tree Heatmap</b> for exact PoB2 DPS/pt rankings.</div>
              </div>
            </button>

            <button type="button" class="ov-guide-row" data-ov-jump="skills">
              <span class="ov-guide-kbd">3</span>
              <div class="ov-guide-body">
                <div class="ov-guide-title">Skills, Mana/s &amp; Spirit Locks</div>
                <div class="ov-guide-desc">Interactive PoE 2 G-Menu with live boss Mana sustain, Spirit overcap guards, and Weapon Set bindings.</div>
              </div>
            </button>

            <button type="button" class="ov-guide-row" data-ov-jump="gear">
              <span class="ov-guide-kbd">4</span>
              <div class="ov-guide-body">
                <div class="ov-guide-title">Gear, Ctrl+D Price Check &amp; Trade 2</div>
                <div class="ov-guide-desc">Hover any item, gem, or waystone in PoE 2 and press <b>Ctrl+D</b> for instant PoB2 DPS/eHP delta + live Ex/Div pricing. Press <b>F6</b> + <b>Ctrl+C</b> to sweep equipped gear.</div>
              </div>
            </button>

            <button type="button" class="ov-guide-row" data-ov-jump="craft">
              <span class="ov-guide-kbd">5</span>
              <div class="ov-guide-body">
                <div class="ov-guide-title">Craft Studio (PoE 2 1.0.1)</div>
                <div class="ov-guide-desc">Interactive crafting workbench, goal probability calculator, deterministic simulator, and recombinator.</div>
              </div>
            </button>

            <button type="button" class="ov-guide-row is-highlight" data-ov-jump="temple">
              <span class="ov-guide-kbd">6</span>
              <div class="ov-guide-body">
                <div class="ov-guide-title">Vaal Temple Solver · 3-Step Ctrl+V Loop</div>
                <div class="ov-guide-desc"><b>1)</b> Paste Console screenshot (<code>Ctrl+V</code>) -> place numbered rooms on the 45° PoE 2 Diamond. <b>2)</b> Run Temple (paste Architect rewards if killed). <b>3)</b> Leave &amp; Close Temple -> paste next Console to auto-sync deleted rooms!</div>
              </div>
            </button>
          </div>

          <div class="ov-hotkeys-mini">
            <span><kbd class="kbd-key">Ctrl+D</kbd> Price/DPS</span>
            <span><kbd class="kbd-key">F5</kbd> Hideout</span>
            <span><kbd class="kbd-key">F6</kbd> Gear Sweep</span>
            <span><kbd class="kbd-key">F7</kbd> Zone Bonus</span>
            <span><kbd class="kbd-key">F9</kbd> HUD</span>
            <span><kbd class="kbd-key">F10</kbd> Regex</span>
            <span><kbd class="kbd-key">,</kbd> Tools &amp; Lens</span>
          </div>
        </div>

        <div class="card ov-home-card">
          <div class="card-hdr">
            <div class="hdr-left">
              <span class="card-title">What's New · Patch Notes</span>
              <span class="pill pill-green pill-xs">PoE 2 1.0.1</span>
            </div>
            <button id="ovOpenUpdaterBtn" type="button" class="btn btn-sm btn-ghost">Check Updates</button>
          </div>

          <div class="ov-patch-list">
            <div class="ov-patch-item">
              <div class="ov-patch-hdr">
                <span class="pill pill-amber pill-xs num">v8.9.3</span>
                <b>All 30 Builds &amp; 20/20 Bundled Guides Live in Build Browser</b>
              </div>
              <ul class="ov-patch-bullets">
                <li>Added all <b>13 previously Guide-Picker-only builds</b> directly into the <b>Build Browser</b> (now <b>30 PoB2-verified builds across all 10 classes</b>, <b>20/20 bundled guides linked</b> with 1-click <b>Set as Target Build</b> &amp; <b>Load as My Character</b>): includes <b>Immortal Headhunter Squire &amp; Chariot Knight</b> (Duelist), <b>Gloomswarm Sprint Autobomber Ritualist</b> (Huntress), <b>Oops Whirling Necrotic &amp; Spectral Impale Infiltrator</b> (Shadow), plus all 10 earlier Meta-Breaker packs.</li>
                <li>Locked in an automated Rust catalog invariant so every bundled guide is guaranteed to appear in the Build Browser on future releases.</li>
              </ul>
            </div>

            <div class="ov-patch-item">
              <div class="ov-patch-hdr">
                <span class="pill pill-xs num">v8.9.2</span>
                <b>3 New PoB2 1.0.1 Lv 1-100 Guides (20 Bundled Total) + v2.0 Audits</b>
              </div>
              <ul class="ov-patch-bullets">
                <li>Bundled complete <b>Lv 1-100 Act-by-Act Leveling + Endgame</b> guides: <b>Gloomswarm Sprint Autobomber Ritualist</b> (Rake/Stomping Ground Lv 1-59 -> 13.34M Real DPS, +209.4% Sprint MS, 4x 0-charge Elevore Charms), <b>Immortal Headhunter Squire &amp; Chariot Knight</b> (Lv 1-21 Blitz -> Lv 22 Pillar Squire -> 1,134 STR, 8,113 Pool, 82.36% Lucky Block, 143k EHP + 3 cheap Squire bug swaps), and <b>Oops Whirling Necrotic &amp; Spectral Impale Infiltrator</b> (Lv 1 Twink kit -> 98.4 uncapped Necrotic Poisons, 65.8k EHP, +57% MS).</li>
                <li>Updated bundled Windripper Amazon, Riptide Invoker, Mountain King Shaman &amp; Thunder Leap Chayula guides to v2.0-v2.2 audited builds (zero unobtainable Tier-0 gems).</li>
              </ul>
            </div>

            <div class="ov-patch-item">
              <div class="ov-patch-hdr">
                <span class="pill pill-xs num">v8.9.0</span>
                <b>Endgame Atlas Passive Trees &amp; Atlas Masters (1.0.1)</b>
              </div>
              <ul class="ov-patch-bullets">
                <li>Added interactive <b>Atlas Tree</b> view inside Tab 2 (<b>Passive Tree | Ascendancy | Atlas Tree</b>) with all <b>7 real Patch 1.0.1 Atlas graphs</b> (Core Atlas 80, Breach, Ritual, Delirium, Abyss, Vaal Temple, Expedition), 47 multi-choice Early/Endgame picks, and BFS-verified step-by-step allocation orders.</li>
                <li>Added the 3-column <b>Atlas Masters Board</b> (<b>Hilda's Hunting</b>, <b>Doryani's Science</b>, <b>Jado's Spycraft</b> — 36 T1–T4 passives with 1-click recommended 4-pt setups), persisted across all builds.</li>
                <li>Bundled &amp; live-validated all <b>17 PoE 2 1.0.1 guides</b> (including all 10 Meta-Breaker packs) with exact passive trees, ascendancies, and campaign quest choices.</li>
              </ul>
            </div>

            <div class="ov-patch-item">
              <div class="ov-patch-hdr">
                <span class="pill pill-xs num">v8.8.3</span>
                <b>Vaal Temple Main Tab (45° Diamond) &amp; Clean Overview Hub</b>
              </div>
              <ul class="ov-patch-bullets">
                <li>Promoted <b>Vaal Temple</b> to Tab 6 (hotkey <kbd class="kbd-key">6</kbd>) with PoE 2's exact <b>45° Diamond orientation</b> (Atziri NE, Entrance SW), upright step badges, and <b>1-paste post-close auto-sync</b>.</li>
              </ul>
            </div>

            <div class="ov-patch-item">
              <div class="ov-patch-hdr">
                <span class="pill pill-xs num">v8.8.0</span>
                <b>Craft Studio &amp; Stash Lens</b>
              </div>
              <ul class="ov-patch-bullets">
                <li>Full PoE 2 1.0.1 Craft Studio workbench + Stash &amp; Reward Lens (open via <b>Tools → Stash Lens</b> or <kbd class="kbd-key">,</kbd>).</li>
              </ul>
            </div>
          </div>

          <div class="ov-patch-footer">
            <button id="ovJumpTempleBtn" type="button" class="btn btn-sm btn-brass">Open Vaal Temple →</button>
            <button id="ovJumpLensBtn" type="button" class="btn btn-sm btn-ghost">Open Stash Lens</button>
            <button id="ovJumpToolsBtn" type="button" class="btn btn-sm btn-ghost">Loot Filter &amp; Utilities</button>
          </div>
        </div>
      `;

      movesEl.querySelectorAll("[data-ov-jump]").forEach(btn => {
        btn.onclick = () => {
          const dest = btn.dataset.ovJump;
          if (dest) ctx.setTab(dest);
        };
      });
      const ovUpdBtn = document.getElementById("ovOpenUpdaterBtn");
      if (ovUpdBtn) ovUpdBtn.onclick = () => ctx.openToolsDrawer(true, "diag");
      const ovJTmp = document.getElementById("ovJumpTempleBtn");
      if (ovJTmp) ovJTmp.onclick = () => ctx.setTab("temple");
      const ovJLens = document.getElementById("ovJumpLensBtn");
      if (ovJLens) ovJLens.onclick = () => ctx.openToolsDrawer(true, "lens");
      const ovJTools = document.getElementById("ovJumpToolsBtn");
      if (ovJTools) ovJTools.onclick = () => ctx.openToolsDrawer(true, "utilities");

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
