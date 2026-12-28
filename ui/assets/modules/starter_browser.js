/* ==========================================================================
   Omen — Curated 10-Class PoE 2 1.0 Starter Build Browser Modal
   Zero emojis, Obsidian & Burnished Gold aesthetic, 1-click Target / Preview
   ========================================================================== */
(() => {
  "use strict";
  window.OmenModules = window.OmenModules || {};

  const POE2_CLASSES = [
    "All",
    "Ranger",
    "Huntress",
    "Warrior",
    "Duelist",
    "Mercenary",
    "Druid",
    "Witch",
    "Sorceress",
    "Shadow",
    "Monk"
  ];

  const ARCHETYPES = ["All", "Ranged", "Melee", "Spell", "Minion", "DoT"];

  const ASCENDANCY_TO_CLASS = {
    deadeye: "Ranger",
    pathfinder: "Ranger",
    amazon: "Huntress",
    ritualist: "Huntress",
    "spirit walker": "Huntress",
    titan: "Warrior",
    warbringer: "Warrior",
    "smith of kitava": "Warrior",
    "master at arms": "Duelist",
    knight: "Duelist",
    gladiator: "Duelist",
    slayer: "Duelist",
    witchhunter: "Mercenary",
    "gemling legionnaire": "Mercenary",
    gemling: "Mercenary",
    tactician: "Mercenary",
    shaman: "Druid",
    oracle: "Druid",
    "blood mage": "Witch",
    infernalist: "Witch",
    lich: "Witch",
    "abyssal lich": "Witch",
    stormweaver: "Sorceress",
    chronomancer: "Sorceress",
    "disciple of varashta": "Sorceress",
    assassin: "Shadow",
    infiltrator: "Shadow",
    trickster: "Shadow",
    invoker: "Monk",
    "acolyte of chayula": "Monk",
    "martial artist": "Monk"
  };

  function resolveBaseClass(raw) {
    const s = String(raw || "").trim();
    if (!s) return "All";
    const lo = s.toLowerCase();
    const direct = POE2_CLASSES.find(c => c !== "All" && c.toLowerCase() === lo);
    if (direct) return direct;
    if (ASCENDANCY_TO_CLASS[lo]) return ASCENDANCY_TO_CLASS[lo];
    for (const [k, v] of Object.entries(ASCENDANCY_TO_CLASS)) {
      if (lo.includes(k)) return v;
    }
    for (const c of POE2_CLASSES) {
      if (c !== "All" && lo.includes(c.toLowerCase())) return c;
    }
    return "All";
  }

  function normalizeStarterBuild(raw) {
    if (!raw || typeof raw !== "object") return null;
    const stagesRaw = raw.stages && typeof raw.stages === "object" ? raw.stages : {};
    const specs = Array.isArray(stagesRaw.specs)
      ? stagesRaw.specs.map((sp, i) => ({
          index: sp && sp.index != null ? Number(sp.index) : (i + 1),
          title: String((sp && sp.title) || `Stage ${i + 1}`).trim(),
          nodeCount: Number((sp && sp.nodeCount) || 0)
        }))
      : [];
    const skillSets = Array.isArray(stagesRaw.skillSets)
      ? stagesRaw.skillSets.map((ss, i) => ({
          id: String(ss && ss.id != null ? ss.id : (i + 1)),
          title: String((ss && ss.title) || `Skills ${i + 1}`).trim()
        }))
      : [];
    const itemSets = Array.isArray(stagesRaw.itemSets)
      ? stagesRaw.itemSets.map((is, i) => ({
          id: String(is && is.id != null ? is.id : (i + 1)),
          title: String((is && is.title) || `Gear ${i + 1}`).trim()
        }))
      : [];
    const mainSkills = Array.isArray(raw.mainSkills)
      ? raw.mainSkills.map(s => (typeof s === "string" ? s : (s && s.name) || "")).map(s => s.trim()).filter(Boolean)
      : [];
    const tags = Array.isArray(raw.tags)
      ? raw.tags.map(t => String(t || "").trim()).filter(Boolean)
      : [];

    return {
      id: String(raw.id || "").trim(),
      name: String(raw.name || "Starter Build").trim(),
      className: String(raw.className || "").trim(),
      ascendancyName: String(raw.ascendancyName || "").trim(),
      archetype: String(raw.archetype || "").trim(),
      tags,
      difficulty: String(raw.difficulty || "").trim(),
      budgetTier: String(raw.budgetTier || "").trim(),
      mainSkills,
      summary: String(raw.summary || "").trim(),
      guidePackId: raw.guidePackId ? String(raw.guidePackId).trim() : "",
      level: Number(raw.level || 0),
      nodeCount: Number(raw.nodeCount || 0),
      anoint: raw.anoint ? String(raw.anoint).trim() : "",
      stages: {
        specs,
        skillSets,
        itemSets,
        activeSpecIndex: stagesRaw.activeSpecIndex != null
          ? Number(stagesRaw.activeSpecIndex)
          : (raw.activeSpecIndex != null ? Number(raw.activeSpecIndex) : null),
        activeSkillSetId: stagesRaw.activeSkillSetId != null
          ? String(stagesRaw.activeSkillSetId)
          : (raw.activeSkillSetId != null ? String(raw.activeSkillSetId) : ""),
        activeItemSetId: stagesRaw.activeItemSetId != null
          ? String(stagesRaw.activeItemSetId)
          : (raw.activeItemSetId != null ? String(raw.activeItemSetId) : "")
      }
    };
  }

  window.OmenModules.createStarterBrowser = function createStarterBrowser(ctx) {
    let modalOpen = false;
    let cachedBuilds = null;
    let loading = false;
    let loadError = "";
    let filterClass = "All";
    let filterArchetype = "All";
    let searchQuery = "";
    let selectedBuildId = "";
    let applyingMode = "";
    const selectedStageByBuild = {};
    let controlsWired = false;

    function getStageSwitcher() {
      return window.OmenModules && window.OmenModules.stageSwitcher ? window.OmenModules.stageSwitcher : null;
    }

    function renderSkillIconHtml(skillName, sizePx = 32) {
      const nm = String(skillName || "").trim();
      if (!nm) return `<span class="starter-art-fallback">${ctx.ico("spark")}</span>`;
      if (typeof ctx.renderSkillGemArt === "function") {
        const html = ctx.renderSkillGemArt(nm, sizePx);
        if (html) return html;
      }
      if (typeof ctx.resolveSkillMedallionVisual === "function") {
        const fb = ctx.resolveSkillMedallionVisual(nm, sizePx);
        if (fb) return fb;
      }
      return `<span class="starter-art-fallback">${ctx.escHtml(nm.slice(0, 2).toUpperCase())}</span>`;
    }

    function getOrInitStageSelection(build) {
      if (!build) return { specIndex: null, skillSetId: null, itemSetId: null };
      if (!selectedStageByBuild[build.id]) {
        const specs = build.stages.specs || [];
        const skillSets = build.stages.skillSets || [];
        const itemSets = build.stages.itemSets || [];
        const prefSpec = build.stages.activeSpecIndex != null && specs.some(s => Number(s.index) === Number(build.stages.activeSpecIndex))
          ? Number(build.stages.activeSpecIndex)
          : (specs.length ? Number(specs[0].index) : null);
        const prefSkill = build.stages.activeSkillSetId && skillSets.some(s => String(s.id) === String(build.stages.activeSkillSetId))
          ? String(build.stages.activeSkillSetId)
          : (skillSets.length ? String(skillSets[0].id) : null);
        const prefItem = build.stages.activeItemSetId && itemSets.some(s => String(s.id) === String(build.stages.activeItemSetId))
          ? String(build.stages.activeItemSetId)
          : (itemSets.length ? String(itemSets[0].id) : null);
        selectedStageByBuild[build.id] = {
          specIndex: prefSpec,
          skillSetId: prefSkill,
          itemSetId: prefItem
        };
      }
      return selectedStageByBuild[build.id];
    }

    function updateStageSelection(build, { specIndex = null, skillSetId = null, itemSetId = null } = {}) {
      if (!build) return;
      const cur = getOrInitStageSelection(build);
      const specs = build.stages.specs || [];
      const skillSets = build.stages.skillSets || [];
      const itemSets = build.stages.itemSets || [];
      const sw = getStageSwitcher();

      let anchorTitle = "";
      let anchorPos = -1;
      let anchorTotal = 0;

      if (specIndex !== null && specIndex !== undefined && specs.length) {
        const idxPos = specs.findIndex(s => Number(s.index) === Number(specIndex));
        if (idxPos >= 0) {
          cur.specIndex = Number(specs[idxPos].index);
          anchorTitle = specs[idxPos].title;
          anchorPos = idxPos;
          anchorTotal = specs.length;
        }
      }
      if (skillSetId !== null && skillSetId !== undefined && skillSets.length) {
        const idxPos = skillSets.findIndex(s => String(s.id) === String(skillSetId));
        if (idxPos >= 0) {
          cur.skillSetId = String(skillSets[idxPos].id);
          if (!anchorTitle) {
            anchorTitle = skillSets[idxPos].title;
            anchorPos = idxPos;
            anchorTotal = skillSets.length;
          }
        }
      }
      if (itemSetId !== null && itemSetId !== undefined && itemSets.length) {
        const idxPos = itemSets.findIndex(s => String(s.id) === String(itemSetId));
        if (idxPos >= 0) {
          cur.itemSetId = String(itemSets[idxPos].id);
          if (!anchorTitle) {
            anchorTitle = itemSets[idxPos].title;
            anchorPos = idxPos;
            anchorTotal = itemSets.length;
          }
        }
      }

      if (sw && anchorTitle) {
        if ((specIndex === null || specIndex === undefined) && specs.length > 1) {
          const m = sw.findStageMatch(specs, anchorTitle, anchorPos, anchorTotal);
          if (m) cur.specIndex = Number(m.index);
        }
        if ((skillSetId === null || skillSetId === undefined) && skillSets.length > 1) {
          const m = sw.findStageMatch(skillSets, anchorTitle, anchorPos, anchorTotal);
          if (m) cur.skillSetId = String(m.id);
        }
        if ((itemSetId === null || itemSetId === undefined) && itemSets.length > 1) {
          const m = sw.findStageMatch(itemSets, anchorTitle, anchorPos, anchorTotal);
          if (m) cur.itemSetId = String(m.id);
        }
      }
    }

    function matchesArchetype(build, arch) {
      if (!arch || arch === "All") return true;
      const want = arch.toLowerCase();
      const bArch = String(build.archetype || "").toLowerCase();
      if (bArch === want || bArch.includes(want)) return true;
      const tagsLo = (build.tags || []).map(t => t.toLowerCase());
      if (want === "dot") {
        return tagsLo.some(t => /\bdot\b|poison|bleed|ignite|chaos dot|damage over time/i.test(t)) || /dot|poison|bleed|ignite/i.test(bArch);
      }
      if (want === "ranged") {
        return tagsLo.some(t => /ranged|bow|crossbow|spear|projectile/i.test(t)) || /ranged|bow|crossbow/i.test(bArch);
      }
      if (want === "melee") {
        return tagsLo.some(t => /melee|slam|strike|quarterstaff|mace|sword|axe|shapeshift/i.test(t)) || /melee|slam|strike/i.test(bArch);
      }
      if (want === "spell") {
        return tagsLo.some(t => /spell|caster|elemental|lightning|cold|fire|arcane/i.test(t)) || /spell|caster/i.test(bArch);
      }
      if (want === "minion") {
        return tagsLo.some(t => /minion|summon|spectre|skeleton|companion|totem/i.test(t)) || /minion|summon/i.test(bArch);
      }
      return tagsLo.some(t => t.includes(want));
    }

    function getFilteredBuilds() {
      const all = Array.isArray(cachedBuilds) ? cachedBuilds : [];
      const q = searchQuery.trim().toLowerCase();
      return all.filter(b => {
        if (filterClass !== "All" && b.className.toLowerCase() !== filterClass.toLowerCase()) return false;
        if (!matchesArchetype(b, filterArchetype)) return false;
        if (q) {
          const hay = [
            b.name,
            b.className,
            b.ascendancyName,
            b.archetype,
            b.difficulty,
            b.budgetTier,
            b.summary,
            b.anoint,
            ...(b.mainSkills || []),
            ...(b.tags || [])
          ].join(" ").toLowerCase();
          if (!hay.includes(q)) return false;
        }
        return true;
      });
    }

    async function fetchStarterBuilds(force = false) {
      if (!force && Array.isArray(cachedBuilds) && cachedBuilds.length > 0) {
        render();
        return;
      }
      if (!ctx.isLocalBridge) {
        loading = false;
        loadError = "Local Omen companion bridge is offline — start the Omen desktop app to browse PoE 2 1.0 starter builds.";
        render();
        return;
      }
      loading = true;
      loadError = "";
      render();
      try {
        const res = await (await ctx.apiFetch("/api/starter-builds", { cache: "no-store" })).json();
        if (res && res.ok && Array.isArray(res.builds)) {
          cachedBuilds = res.builds.map(normalizeStarterBuild).filter(Boolean);
          loadError = "";
          const subEl = document.getElementById("starterBrowserSub");
          if (subEl) {
            const cnt = Number(res.count || cachedBuilds.length);
            const clsSet = new Set(cachedBuilds.map(b => b.className).filter(Boolean));
            subEl.textContent = `${cnt} PoB2-verified build${cnt === 1 ? "" : "s"} across ${clsSet.size || 10} classes`;
          }
        } else {
          loadError = (res && res.error) || "Could not load PoE 2 1.0 starter builds.";
        }
      } catch (e) {
        loadError = `Starter build service unreachable (${e && e.message ? e.message : "booting"}).`;
      } finally {
        loading = false;
        render();
      }
    }

    function hasExistingCharacterLoaded() {
      const hasPob = Boolean(ctx.pobImportState && ctx.pobImportState.nodes && ctx.pobImportState.nodes.size > 0);
      const gearCnt = typeof ctx.getEffectiveGearMap === "function" ? Object.keys(ctx.getEffectiveGearMap()).length : 0;
      return hasPob || gearCnt > 0;
    }

    async function applyStarterBuild(build, mode) {
      if (!build || applyingMode) return;
      if (!ctx.isLocalBridge) {
        ctx.showToast("Waiting for local companion engine...");
        return;
      }
      const sel = getOrInitStageSelection(build);
      const payload = {
        id: build.id,
        mode
      };
      if (sel.specIndex !== null && sel.specIndex !== undefined) payload.selectSpecIndex = Number(sel.specIndex);
      if (sel.skillSetId) payload.selectSkillSetId = String(sel.skillSetId);
      if (sel.itemSetId) payload.selectItemSetId = String(sel.itemSetId);
      if (build.guidePackId) payload.activateGuide = true;

      applyingMode = mode;
      renderPreview(build);
      try {
        const res = await (await ctx.apiFetch("/api/starter-builds/apply", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify(payload)
        })).json();

        if (!res || !res.ok) {
          ctx.showToast((res && res.error) || `Could not apply starter build "${build.name}".`);
          return;
        }
        if (typeof res.stateRev === "number" && typeof ctx.advanceServerStateRev === "function") {
          ctx.advanceServerStateRev(res.stateRev);
        }

        const freshSt = res.state || await ctx.apiFetch("/api/state", { cache: "no-store" }).then(r => r.json()).catch(() => null);
        if (freshSt) {
          ctx.liveServerState = freshSt;
        }

        const activeSpec = (build.stages.specs || []).find(s => Number(s.index) === Number(sel.specIndex));
        const activeSkillSet = (build.stages.skillSets || []).find(s => String(s.id) === String(sel.skillSetId));
        const activeItemSet = (build.stages.itemSets || []).find(s => String(s.id) === String(sel.itemSetId));
        const stageTag = (activeSpec && build.stages.specs.length > 1)
          ? ` (${activeSpec.title})`
          : ((activeSkillSet && build.stages.skillSets.length > 1)
            ? ` (${activeSkillSet.title})`
            : ((activeItemSet && build.stages.itemSets.length > 1) ? ` (${activeItemSet.title})` : ""));

        if (mode === "target") {
          const targetObj = res.targetPobImport || res.targetBuild || res.target || (freshSt && freshSt.targetPobImport) || (Array.isArray(res.nodes) ? res : null);
          if (targetObj && typeof ctx.applyTargetBuildData === "function") {
            ctx.applyTargetBuildData(targetObj, true);
          } else if (freshSt && typeof ctx.maybeApplyBackgroundPobImport === "function") {
            ctx.maybeApplyBackgroundPobImport(freshSt);
          }
          if (res.guide && typeof ctx.applyActiveGuidePack === "function") {
            const targetSkills = Array.isArray(res.targetSkills) ? res.targetSkills : [];
            const targetBundle = res.targetBundle || null;
            ctx.applyActiveGuidePack(res.guide, targetSkills, targetBundle);
          }
          if (typeof ctx.fetchGuidePacksList === "function") {
            await ctx.fetchGuidePacksList(false);
          }
          if (res.activatedGuideId && typeof ctx.refreshTreeAtlas === "function") {
            await ctx.refreshTreeAtlas(false);
          }
          if (ctx.onboardingWizardMod) ctx.onboardingWizardMod.dismiss(false);
          close();
          if (ctx.state.activeTab === "overview") {
            ctx.setTab("tree");
          } else {
            ctx.renderAll();
            if (ctx.state.activeTab === "tree" && typeof ctx.fitBuildNodes === "function") {
              ctx.fitBuildNodes(true);
            }
          }
          ctx.showToast(`Target Build set: ${build.name}${stageTag}`);
        } else {
          const charObj = res.character || res.pobImport || (freshSt && freshSt.pobImport) || (Array.isArray(res.nodes) ? res : null);
          if (res.sheet) ctx.pobSheet = res.sheet;
          else if (charObj && charObj.pobCalc) ctx.pobSheet = charObj.pobCalc;
          else if (freshSt && freshSt.pobCalc) ctx.pobSheet = freshSt.pobCalc;
          const starterLvl = Number(
            res.level ||
            (res.sheet && res.sheet.level) ||
            (charObj && (charObj.level || (charObj.pobCalc && charObj.pobCalc.level))) ||
            build.level || 0
          );
          if (Number.isFinite(starterLvl) && starterLvl > 0) {
            ctx.state.level = Math.max(1, Math.min(100, Math.round(starterLvl)));
          }
          if (freshSt && typeof ctx.hydrateEquippedGearFromServer === "function") {
            ctx.hydrateEquippedGearFromServer(freshSt, true);
          }
          if (typeof ctx.fetchGuidePacksList === "function") {
            await ctx.fetchGuidePacksList(false);
          } else if (res.guide && typeof ctx.applyActiveGuidePack === "function") {
            ctx.applyActiveGuidePack(res.guide, res.targetSkills, res.targetBundle);
          }
          if (charObj && typeof ctx.applyPobImportData === "function") {
            ctx.applyPobImportData(charObj);
          }
          if (ctx.onboardingWizardMod) ctx.onboardingWizardMod.dismiss(false);
          else ctx.state.onboardingDismissed = true;
          ctx.saveState();
          if (typeof ctx.refreshTreeAtlas === "function") {
            await ctx.refreshTreeAtlas(false);
          }
          if (typeof ctx.pollPobCharacterSheet === "function") ctx.pollPobCharacterSheet(true);
          if (typeof ctx.fetchPobSkills === "function") ctx.fetchPobSkills(true);
          ctx.renderAll();
          close();
          ctx.showToast(`Loaded Starter Character: ${build.name}${stageTag}`);
        }
      } catch (e) {
        ctx.showToast(`Starter build apply failed: ${e && e.message ? e.message : "engine error"}`);
      } finally {
        applyingMode = "";
        if (modalOpen) renderPreview(build);
      }
    }

    function renderFilters() {
      const filtersEl = document.getElementById("starterBrowserFilters");
      if (!filtersEl) return;
      const all = Array.isArray(cachedBuilds) ? cachedBuilds : [];
      const classCounts = {};
      for (const b of all) {
        const k = String(b.className || "").toLowerCase();
        if (k) classCounts[k] = (classCounts[k] || 0) + 1;
      }

      filtersEl.innerHTML = `
        <div class="starter-filter-row" role="group" aria-label="Filter by Class">
          <span class="starter-filter-lbl">Class</span>
          <div class="starter-chip-track">
            ${POE2_CLASSES.map(cls => {
              const isAct = filterClass.toLowerCase() === cls.toLowerCase();
              const cnt = cls === "All" ? all.length : (classCounts[cls.toLowerCase()] || 0);
              return `<button type="button" class="starter-filter-chip${isAct ? " is-active" : ""}" data-starter-cls="${ctx.escHtml(cls)}">${ctx.escHtml(cls)}${all.length && cls !== "All" && cnt > 0 ? `<span class="starter-chip-cnt num">${cnt}</span>` : ""}</button>`;
            }).join("")}
          </div>
        </div>
        <div class="starter-filter-row" role="group" aria-label="Filter by Archetype">
          <span class="starter-filter-lbl">Style</span>
          <div class="starter-chip-track">
            ${ARCHETYPES.map(arch => {
              const isAct = filterArchetype.toLowerCase() === arch.toLowerCase();
              return `<button type="button" class="starter-filter-chip is-arch${isAct ? " is-active" : ""}" data-starter-arch="${ctx.escHtml(arch)}">${ctx.escHtml(arch)}</button>`;
            }).join("")}
          </div>
        </div>
      `;

      filtersEl.querySelectorAll("[data-starter-cls]").forEach(btn => {
        btn.onclick = () => {
          filterClass = btn.dataset.starterCls || "All";
          render();
        };
      });
      filtersEl.querySelectorAll("[data-starter-arch]").forEach(btn => {
        btn.onclick = () => {
          filterArchetype = btn.dataset.starterArch || "All";
          render();
        };
      });
    }

    function difficultyPillClass(diff) {
      const lo = String(diff || "").toLowerCase();
      if (lo.includes("beginner") || lo.includes("easy") || lo.includes("starter")) return "pill-green";
      if (lo.includes("advanced") || lo.includes("hard") || lo.includes("expert")) return "pill-red";
      return "pill-amber";
    }

    function budgetPillClass(budget) {
      const lo = String(budget || "").toLowerCase();
      if (lo.includes("ssf") || lo.includes("starter") || lo.includes("league") || lo.includes("budget") || lo.includes("low")) return "pill-green";
      if (lo.includes("high") || lo.includes("endgame") || lo.includes("expensive")) return "pill-pink";
      return "pill-blue";
    }

    function renderPreview(build) {
      const prevEl = document.getElementById("starterBrowserPreview");
      if (!prevEl) return;

      if (loading && !cachedBuilds) {
        prevEl.innerHTML = `<div class="starter-preview-empty">${ctx.renderSkeletonRows(5, "omen-skeleton-row")}</div>`;
        return;
      }
      if (!build) {
        prevEl.innerHTML = `
          <div class="starter-preview-empty">
            <div style="font-weight:700;color:var(--gold-bright);margin-bottom:4px;">Select a Starter Build</div>
            <div class="dim" style="font-size:11.5px;">Choose any PoE 2 1.0 build on the left to inspect its progression stages, main skills, passive count, and target anoint.</div>
          </div>
        `;
        return;
      }

      const sel = getOrInitStageSelection(build);
      const specs = build.stages.specs || [];
      const skillSets = build.stages.skillSets || [];
      const itemSets = build.stages.itemSets || [];
      const activeSpec = specs.find(s => Number(s.index) === Number(sel.specIndex)) || specs[0] || null;
      const effNodeCount = (activeSpec && activeSpec.nodeCount > 0) ? activeSpec.nodeCount : build.nodeCount;
      const mainSkill = build.mainSkills[0] || build.name;
      const sw = getStageSwitcher();

      let stageSelectorHtml = "";
      if (sw && (specs.length > 1 || skillSets.length > 1 || itemSets.length > 1)) {
        let stageKind = "spec";
        let stageItems = [];
        let activeVal = "";
        let kickerTitle = "";
        if (specs.length > 1) {
          stageKind = "spec";
          stageItems = specs.map(sp => ({
            value: String(sp.index),
            label: sp.title,
            title: sp.nodeCount > 0 ? `${sp.title} (${sp.nodeCount} passives)` : sp.title
          }));
          activeVal = String(sel.specIndex != null ? sel.specIndex : specs[0].index);
          kickerTitle = `Build Stage (${specs.length} Stages Synced)`;
        } else if (skillSets.length > 1) {
          stageKind = "skillSet";
          stageItems = skillSets.map(ss => ({
            value: String(ss.id),
            label: ss.title,
            title: ss.title
          }));
          activeVal = String(sel.skillSetId != null ? sel.skillSetId : skillSets[0].id);
          kickerTitle = `Skill Stage (${skillSets.length} Skill Sets)`;
        } else {
          stageKind = "itemSet";
          stageItems = itemSets.map(is => ({
            value: String(is.id),
            label: is.title,
            title: is.title
          }));
          activeVal = String(sel.itemSetId != null ? sel.itemSetId : itemSets[0].id);
          kickerTitle = `Gear Stage (${itemSets.length} Gear Sets)`;
        }
        stageSelectorHtml = `
          <div class="starter-preview-section">
            <div class="starter-preview-kicker">${ctx.escHtml(kickerTitle)}</div>
            ${sw.renderControlHtml({
              scope: "target",
              kind: stageKind,
              items: stageItems,
              activeValue: activeVal,
              ariaLabel: "Preview starter build stage",
              compact: false
            }, ctx.escHtml)}
          </div>
        `;
      }

      const skillsStripHtml = build.mainSkills.length
        ? `<div class="starter-preview-section">
            <div class="starter-preview-kicker">Core Skills</div>
            <div class="starter-preview-skills">
              ${build.mainSkills.map(sk => `
                <div class="starter-skill-chip">
                  <span class="starter-skill-chip-art">${renderSkillIconHtml(sk, 22)}</span>
                  <span>${ctx.escHtml(sk)}</span>
                </div>
              `).join("")}
            </div>
          </div>`
        : "";

      const anointHtml = build.anoint
        ? `<div class="starter-stat-box">
            <span class="starter-stat-lbl">Target Anoint</span>
            <span class="starter-stat-val is-gold">${ctx.ico("spark")} ${ctx.escHtml(build.anoint)}</span>
          </div>`
        : "";

      const tagsHtml = build.tags.length
        ? `<div class="starter-tags-row">
            ${build.tags.slice(0, 8).map(t => `<span class="pill pill-xs">${ctx.escHtml(t)}</span>`).join("")}
          </div>`
        : "";

      const isTargetBusy = applyingMode === "target";
      const isCharBusy = applyingMode === "character";
      const hasChar = hasExistingCharacterLoaded();

      prevEl.innerHTML = `
        <div class="starter-preview-hdr">
          <div class="starter-preview-art">${renderSkillIconHtml(mainSkill, 44)}</div>
          <div class="starter-preview-title-wrap">
            <div class="starter-preview-title">${ctx.escHtml(build.name)}</div>
            <div class="starter-preview-sub">
              <span>${ctx.escHtml(build.className)}${build.ascendancyName ? ` / ${ctx.escHtml(build.ascendancyName)}` : ""}</span>
              ${build.level > 0 ? `<span class="pill pill-xs num">Lv ${build.level}</span>` : ""}
              ${build.guidePackId ? `<span class="pill pill-amber pill-xs">Guide Pack</span>` : ""}
            </div>
          </div>
        </div>

        ${build.summary ? `<div class="starter-preview-summary">${ctx.escHtml(build.summary)}</div>` : ""}

        ${stageSelectorHtml}
        ${skillsStripHtml}

        <div class="starter-preview-stats">
          <div class="starter-stat-box">
            <span class="starter-stat-lbl">Passives</span>
            <span class="starter-stat-val num">${effNodeCount > 0 ? `${effNodeCount} Nodes` : "Verified"}</span>
          </div>
          ${build.archetype ? `<div class="starter-stat-box">
            <span class="starter-stat-lbl">Archetype</span>
            <span class="starter-stat-val">${ctx.escHtml(build.archetype)}</span>
          </div>` : ""}
          ${build.difficulty ? `<div class="starter-stat-box">
            <span class="starter-stat-lbl">Difficulty</span>
            <span class="starter-stat-val"><span class="pill ${difficultyPillClass(build.difficulty)} pill-xs">${ctx.escHtml(build.difficulty)}</span></span>
          </div>` : ""}
          ${build.budgetTier ? `<div class="starter-stat-box">
            <span class="starter-stat-lbl">Budget</span>
            <span class="starter-stat-val"><span class="pill ${budgetPillClass(build.budgetTier)} pill-xs">${ctx.escHtml(build.budgetTier)}</span></span>
          </div>` : ""}
          ${anointHtml}
        </div>

        ${tagsHtml}

        <div class="starter-preview-ctas">
          <button id="starterApplyTargetBtn" type="button" class="btn btn-gold-cta starter-cta-primary" ${applyingMode ? "disabled" : ""} title="Follow this build as your Target Plan without overwriting your live character">
            ${isTargetBusy ? "Setting Target Build…" : "Set as Target Build"}
          </button>
          <button id="starterApplyCharBtn" type="button" class="btn starter-cta-secondary" ${applyingMode ? "disabled" : ""} title="${hasChar ? "Replaces your currently loaded character preview (click twice to confirm)" : "Load this starter build directly into My Character to preview live DPS, skills & gear"}">
            ${isCharBusy ? "Loading Preview…" : "Load as My Character (Preview)"}
          </button>
          <div class="dim" style="font-size:10.5px;line-height:1.4;">
            <b>Set as Target Build</b> overlays Gold / Red / Rose passive diffs &amp; gem gaps without touching your own character.
          </div>
        </div>
      `;

      if (sw) {
        sw.wire(prevEl, ctx, {
          onSelect: ({ payload }) => {
            updateStageSelection(build, payload);
            renderPreview(build);
          }
        });
      }

      const tgtBtn = document.getElementById("starterApplyTargetBtn");
      if (tgtBtn) {
        tgtBtn.onclick = () => applyStarterBuild(build, "target");
      }
      const charBtn = document.getElementById("starterApplyCharBtn");
      if (charBtn) {
        charBtn.onclick = (ev) => {
          const run = () => applyStarterBuild(build, "character");
          if (hasExistingCharacterLoaded() && typeof ctx.confirmTwice === "function") {
            ctx.confirmTwice(ev.currentTarget, "Load as My Character (Preview)", run);
          } else {
            run();
          }
        };
      }
    }

    function render() {
      const listEl = document.getElementById("starterBrowserList");
      const countEl = document.getElementById("starterBrowserMatchCount");
      if (!listEl) return;

      renderFilters();

      if (loading && !cachedBuilds) {
        listEl.innerHTML = ctx.renderSkeletonRows(6, "omen-skeleton-row");
        renderPreview(null);
        return;
      }

      if (loadError && (!cachedBuilds || !cachedBuilds.length)) {
        listEl.innerHTML = `
          <div class="omen-inline-err" style="margin:8px;">
            <span>${ctx.ico("warn")} ${ctx.escHtml(loadError)}</span>
            <button id="starterRetryBtn" type="button" class="btn btn-sm">Retry</button>
          </div>
        `;
        const rb = document.getElementById("starterRetryBtn");
        if (rb) rb.onclick = () => fetchStarterBuilds(true);
        renderPreview(null);
        return;
      }

      const list = getFilteredBuilds();
      if (countEl) {
        countEl.textContent = `${list.length} build${list.length === 1 ? "" : "s"}`;
      }

      if (!list.length) {
        listEl.innerHTML = `
          <div class="omen-empty-state" style="margin:8px;">
            <span>No starter builds match these filters.</span>
            <button id="starterResetFiltersBtn" type="button" class="btn btn-sm">Reset Filters</button>
          </div>
        `;
        const rfb = document.getElementById("starterResetFiltersBtn");
        if (rfb) {
          rfb.onclick = () => {
            filterClass = "All";
            filterArchetype = "All";
            searchQuery = "";
            const inp = document.getElementById("starterSearchInput");
            const clr = document.getElementById("starterSearchClear");
            if (inp) inp.value = "";
            if (clr) clr.style.display = "none";
            render();
          };
        }
        renderPreview(null);
        return;
      }

      let activeBuild = list.find(b => b.id === selectedBuildId) || list[0];
      selectedBuildId = activeBuild.id;

      listEl.innerHTML = list.map(b => {
        const isSel = b.id === selectedBuildId;
        const leadSkill = b.mainSkills[0] || b.name;
        const stageCnt = b.stages
          ? Math.max((b.stages.specs || []).length, (b.stages.skillSets || []).length, (b.stages.itemSets || []).length)
          : 0;
        return `
          <div class="starter-card${isSel ? " is-selected" : ""}" tabindex="0" role="option" aria-selected="${isSel ? "true" : "false"}" data-starter-id="${ctx.escHtml(b.id)}">
            <div class="starter-card-art">${renderSkillIconHtml(leadSkill, 32)}</div>
            <div class="starter-card-meta">
              <div class="starter-card-title-row">
                <span class="starter-card-name">${ctx.escHtml(b.name)}</span>
                ${stageCnt > 1 ? `<span class="pill pill-amber pill-xs num">${stageCnt} Stages</span>` : ""}
              </div>
              <div class="starter-card-class">
                ${ctx.escHtml(b.className)}${b.ascendancyName ? ` / ${ctx.escHtml(b.ascendancyName)}` : ""}
              </div>
              <div class="starter-card-badges">
                ${b.archetype ? `<span class="pill pill-xs">${ctx.escHtml(b.archetype)}</span>` : ""}
                ${b.difficulty ? `<span class="pill ${difficultyPillClass(b.difficulty)} pill-xs">${ctx.escHtml(b.difficulty)}</span>` : ""}
                ${b.budgetTier ? `<span class="pill ${budgetPillClass(b.budgetTier)} pill-xs">${ctx.escHtml(b.budgetTier)}</span>` : ""}
              </div>
            </div>
          </div>
        `;
      }).join("");

      listEl.querySelectorAll(".starter-card[data-starter-id]").forEach(card => {
        const pick = () => {
          const id = card.dataset.starterId;
          if (!id || id === selectedBuildId) return;
          selectedBuildId = id;
          listEl.querySelectorAll(".starter-card").forEach(el => {
            const on = el.dataset.starterId === selectedBuildId;
            el.classList.toggle("is-selected", on);
            el.setAttribute("aria-selected", on ? "true" : "false");
          });
          const chosen = list.find(b => b.id === selectedBuildId);
          renderPreview(chosen || null);
        };
        card.onclick = pick;
        card.onkeydown = (ev) => {
          if (ev.key === "Enter" || ev.key === " ") {
            ev.preventDefault();
            pick();
          }
        };
      });

      renderPreview(activeBuild);
    }

    function wireModalChrome() {
      if (controlsWired) return;
      controlsWired = true;
      const closeBtn = document.getElementById("closeStarterBrowserBtn");
      const backdrop = document.getElementById("starterBrowserBackdrop");
      const searchInp = document.getElementById("starterSearchInput");
      const searchClr = document.getElementById("starterSearchClear");
      if (closeBtn) closeBtn.onclick = () => close();
      if (backdrop) backdrop.onclick = () => close();
      if (searchInp) {
        searchInp.oninput = () => {
          searchQuery = searchInp.value || "";
          if (searchClr) searchClr.style.display = searchQuery ? "inline-flex" : "none";
          render();
        };
      }
      if (searchClr) {
        searchClr.onclick = () => {
          searchQuery = "";
          if (searchInp) {
            searchInp.value = "";
            searchInp.focus();
          }
          searchClr.style.display = "none";
          render();
        };
      }
    }

    function open(opts = {}) {
      wireModalChrome();
      if (ctx.syncCenterOpen && typeof ctx.openSyncCenter === "function") ctx.openSyncCenter(false);
      if (ctx.toolsDrawerOpen && typeof ctx.openToolsDrawer === "function") ctx.openToolsDrawer(false);

      if (opts && typeof opts.className === "string" && opts.className.trim()) {
        filterClass = resolveBaseClass(opts.className);
      } else if (opts && opts.resetFilters) {
        filterClass = "All";
      }
      if (opts && typeof opts.archetype === "string" && opts.archetype.trim()) {
        filterArchetype = opts.archetype;
      } else if (opts && opts.resetFilters) {
        filterArchetype = "All";
      }
      if (opts && typeof opts.query === "string") {
        searchQuery = opts.query;
      } else if (opts && opts.resetFilters) {
        searchQuery = "";
      }

      const searchInp = document.getElementById("starterSearchInput");
      const searchClr = document.getElementById("starterSearchClear");
      if (searchInp) searchInp.value = searchQuery;
      if (searchClr) searchClr.style.display = searchQuery ? "inline-flex" : "none";

      const modal = document.getElementById("starterBrowserModal");
      const backdrop = document.getElementById("starterBrowserBackdrop");
      if (backdrop) backdrop.style.display = "block";
      if (modal) modal.style.display = "flex";
      modalOpen = true;

      if (!cachedBuilds || !cachedBuilds.length) {
        fetchStarterBuilds(false);
      } else {
        render();
      }
    }

    function close() {
      const modal = document.getElementById("starterBrowserModal");
      const backdrop = document.getElementById("starterBrowserBackdrop");
      if (modal) modal.style.display = "none";
      if (backdrop) backdrop.style.display = "none";
      modalOpen = false;
    }

    function isOpen() {
      return modalOpen;
    }

    return {
      open,
      close,
      isOpen,
      fetchStarterBuilds,
      render,
      resolveBaseClass
    };
  };
})();
