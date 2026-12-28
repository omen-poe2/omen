/* ==========================================================================
   Omen — Skills & Gems Tab (G-Menu, Spirit Budget, Gemling Tracker, Roadmap)
   ========================================================================== */
(() => {
  "use strict";
  window.OmenModules = window.OmenModules || {};

  window.OmenModules.createSkillsTab = function createSkillsTab(ctx) {
    // Module-private state (NEVER cache mutable ctx primitives at init time)
    let skillsViewFilter = "all";
    let skillsRailTab = "links";
    let skillsSearchQuery = "";
    let skillsDiffOnlyChanges = false;
    let skillsPriorityQueueOpen = true;
    let skillsQueueShowAllMissing = false;

    let pobSkillsDraft = null;
    let pobSkillsCustomActive = false;
    let pobSkillsFreshScan = false;
    let pobSkillsLastGroup = null;
    let pobSkillsDirty = false;
    let pobSkillsLoading = false;
    let pobGemCatalog = [];
    let pobGemCatalogReloadGen = -1;
    let pobGemCatalogLoading = false;
    let showGuideTargetsInGPanel = true;
    let pobPasteGemDraft = "";

    // True for both non-imported ARC Mercenary mode AND imported Gemling characters explicitly following the bundled ARC Overdrive guide
    // (never triggers for fresh installs, custom Target Builds, custom community guides, non-Mercenaries, Witchhunters, or Tacticians).
    function isArcGuideSkillsActive() {
      if (ctx.isArcMercBuild()) return true;
      if (ctx.hasCustomTargetBuild() || ctx.isCustomGuidePackActive()) return false;
      return Boolean(
        ctx.isPobImportMatchingActiveGuide() &&
        ctx.activeGuidePack &&
        ctx.activeGuidePack.id === "arc_overdrive_v2_gemling"
      );
    }

    // =========================================================================
    // SPIRIT RESERVATION HELPERS (PoB2 1.0 Gem Catalog + Offline Fallback)
    // =========================================================================
    const POE2_GEM_REQ_LEVELS = [0, 3, 6, 10, 14, 18, 22, 26, 31, 36, 41, 46, 52, 58, 64, 66, 72, 78, 84, 90];
    function maxGemLvlForChar(cLvl) {
      const lv = Math.max(1, Number(cLvl || 1));
      let best = 1;
      for (let idx = 0; idx < POE2_GEM_REQ_LEVELS.length; idx++) {
        if (lv >= POE2_GEM_REQ_LEVELS[idx]) best = idx + 1;
      }
      return best;
    }

    function getDefaultEffectiveGemLevel() {
      const cLvl = Number((ctx && ctx.pobSheet && ctx.pobSheet.level) || (ctx && ctx.state && ctx.state.level) || 1);
      return maxGemLvlForChar(cLvl);
    }

    function getBaseSpiritCostForSkillName(skillName, gemLevel = null) {
      const lo = String(skillName || "").toLowerCase().trim();
      if (!lo) return 0;
      if (/virtuous barrier/.test(lo)) return 0;
      const rawLvl = (gemLevel != null && Number.isFinite(Number(gemLevel)) && Number(gemLevel) > 0)
        ? Number(gemLevel)
        : (typeof getDefaultEffectiveGemLevel === "function" ? getDefaultEffectiveGemLevel() : 1);
      const lvlIdx = Math.max(1, Math.min(21, Math.round(rawLvl))) - 1;
      // 1. PoE 2 1.0 level-scaled Skeletal Minion Spirit curves (verified against Data/Skills/act_int.lua & live_sync.rs:389-406)
      if (/skeletal brute/.test(lo)) {
        return [165, 119, 91, 74, 63, 63, 58, 58, 58, 54, 54, 54, 51, 51, 51, 51, 48, 48, 48, 48, 46][lvlIdx];
      }
      if (/skeletal frost mage/.test(lo)) {
        return [120, 87, 66, 54, 49, 49, 46, 46, 46, 43, 43, 43, 41, 41, 41, 41, 39, 39, 39, 39, 38][lvlIdx];
      }
      if (/skeletal storm mage/.test(lo)) {
        return [120, 87, 66, 54, 49, 49, 45, 45, 45, 42, 42, 42, 40, 40, 40, 40, 39, 39, 39, 39, 38][lvlIdx];
      }
      if (/skeletal arsonist/.test(lo)) {
        return [90, 65, 50, 47, 47, 47, 44, 44, 44, 42, 42, 42, 40, 40, 40, 40, 39, 39, 39, 39, 38][lvlIdx];
      }
      if (/skeletal (reaver|sniper)/.test(lo)) {
        return [90, 65, 50, 41, 37, 37, 35, 35, 35, 33, 33, 33, 31, 31, 31, 31, 30, 30, 30, 30, 29][lvlIdx];
      }
      if (/skeletal (cleric|warrior)/.test(lo)) {
        return [60, 44, 33, 27, 25, 25, 23, 23, 23, 22, 22, 22, 21, 21, 21, 21, 20, 20, 20, 20, 19][lvlIdx];
      }
      // 2. Live PoB2 1.0 gem catalog (/api/calc/gems) is authoritative for flat-cost skills when available
      const meta = lookupGemMeta(skillName);
      if (meta && typeof meta.spiritCost === "number" && Number.isFinite(meta.spiritCost) && meta.spiritCost > 0) {
        return Math.round(meta.spiritCost);
      }
      // 3. Accurate PoE 2 1.0 offline fallback table (validated against Data/Skills/*.lua)
      // 100-Spirit Meta triggers & major persistent buffs
      if (/cast on (critical|dodge|elemental ailment|freeze|ignite|shock)|archmage|trinity|rhoa mount|eternal rage|dead ringer/.test(lo)) return 100;
      // 60-Spirit triggers, invocations & buffs
      if (/cast on melee (kill|stun)|blasphemy|\bblink\b|elemental invocation|feral invocation|elemental conflux|grim bargain|cloak of darkness|projected mirage|sacrifice|wolf pack|enduring legacy/.test(lo)) return 60;
      // 50-Spirit Spectre
      if (/^spectre:|bind spectre|raise spectre/.test(lo)) return 50;
      // 30-Spirit persistent buffs, heralds, banners & invocations (complete PoE 2 1.0 set)
      if (/cast on minion death|grim feast|barrier invocation|reaper'?s invocation|herald of|wind dancer|combat frenzy|charge regulation|charge infusion|ghost dance|scavenged plating|overwhelming presence|attrition|berserk|lingering illusion|time of need|alchemist|magma barrier|arctic armour|barkskin|convalescence|raging spirits|banner|withering presence|siphon elements|mana remnants|arcane parry|briarpatch|explosive transmutation|iron ward|jagged edge|leylines|plague bearer|ravenous swarm|remnants of kalguur|savage fury|scrap collector|seething metal|shard scavenger|spirits of solerai|trail of caltrops|verisium manifestations/.test(lo)) return 30;
      return 0;
    }

    function getEffectiveBaseSpiritCost(lead) {
      if (lead && typeof lead === "object") {
        const exact = Number(lead.spiritCost);
        if (Number.isFinite(exact) && exact > 0) return Math.round(exact);
        const lvl = Number(lead.level || 0);
        return getBaseSpiritCostForSkillName(lead.name, lvl > 0 ? lvl : null);
      }
      return getBaseSpiritCostForSkillName(lead);
    }

    function getSpiritSupportExtraCost(gemName, baseBuffSpirit = 30, curFlat = 0, curMult = 1.0) {
      const lo = String(gemName || "").toLowerCase().trim();
      if (!lo) return { flat: 0, mult: 1.0, total: 0 };
      const base = Math.max(0, Number(baseBuffSpirit) || 0);
      const cFlat = Math.max(0, Number(curFlat) || 0);
      const cMult = (Number.isFinite(Number(curMult)) && Number(curMult) > 0) ? Number(curMult) : 1.0;
      // Exact PoB2 core.lua:729-731 pob_round formula preserving (base + flat) * mult cross-terms
      const calcDelta = (addFlat, addMult) => {
        const before = (base > 0 || cFlat > 0) ? Math.max(0, Math.round((base + cFlat) * cMult)) : 0;
        const after = (base > 0 || (cFlat + addFlat) > 0)
          ? Math.max(0, Math.round((base + cFlat + addFlat) * cMult * addMult))
          : 0;
        return after - before;
      };
      // 1. Live PoB2 1.0 gem catalog (/api/calc/gems) is always authoritative when meta is found
      const meta = lookupGemMeta(gemName);
      if (meta) {
        const flat = Number(meta.supportSpiritFlat || 0);
        const mult = (meta.reservationMult != null && Number.isFinite(Number(meta.reservationMult))) ? Number(meta.reservationMult) : 1.0;
        return { flat, mult, total: calcDelta(flat, mult) };
      }
      // 2. Accurate PoE 2 1.0 offline fallback table (validated against Data/Skills/sup_*.lua)
      const isT2 = /\bii$/.test(lo) || /two$/i.test(lo);
      let flat = 0;
      let mult = 1.0;
      // Flat Spirit supports
      if (lo.includes("clarity")) flat = isT2 ? 20 : 10;
      else if (lo.includes("cannibalism")) flat = isT2 ? 30 : 15;
      else if (lo.includes("vitality")) flat = isT2 ? 40 : 20;
      else if (lo.includes("precision")) flat = isT2 ? 20 : 10;
      else if (lo.includes("herbalism") || lo.includes("mysticism") || lo.includes("upwelling") || lo.includes("puppet master") || lo.includes("puppetmaster")) flat = isT2 ? 30 : 15;
      else if (lo.includes("direstrike") || lo.includes("thornskin")) flat = isT2 ? 40 : 20;
      else if (lo.includes("warm blooded") || lo.includes("warmblooded") || lo.includes("strong hearted") || lo.includes("stronghearted") || lo.includes("cool headed") || lo.includes("coolheaded")) flat = 15;
      else if (lo.includes("deadly herald") || lo.includes("deadlyherald")) flat = 20;
      else if (lo.includes("seraph's heart") || lo.includes("seraphs heart")) flat = 45;
      else if (lo.includes("atmospheric mana") || lo.includes("arbiter's reach") || lo.includes("arbiters reach") || lo.includes("her declaration") || lo.includes("tangmazu's thurible") || lo.includes("tangmazus thurible")) flat = 30;
      else if (lo.includes("refraction") || lo.includes("subjugation") || lo.includes("healing runes")) flat = 10;
      // Reservation multiplier supports (including negative reduction on Dialla's Desire!)
      else if (lo.includes("heightened curse")) mult = 1.40;
      else if (lo.includes("hulking minions")) mult = 1.30;
      else if (lo.includes("catha's brilliance") || lo.includes("cathas brilliance")) mult = 1.25;
      else if (lo.includes("find weakness") || lo.includes("khatal's rejuvenation") || lo.includes("khatals rejuvenation")) mult = 1.20;
      else if (lo.includes("durability") || lo.includes("essence harvest")) mult = 1.10;
      else if (lo.includes("dialla's desire") || lo.includes("diallas desire")) mult = 0.90;
      return { flat, mult, total: calcDelta(flat, mult) };
    }

    function computeSkillGroupSpiritSummary(lead, sups = []) {
      if (!lead) {
        return { baseSp: 0, flatSum: 0, multProd: 1.0, countN: 1, perUnitSp: 0, extraSp: 0, totalSp: 0, isMultiRes: false };
      }
      const baseSp = getEffectiveBaseSpiritCost(lead);
      let flatSum = 0;
      let multProd = 1.0;
      for (const sp of (Array.isArray(sups) ? sups : [])) {
        if (sp && sp.enabled !== false) {
          const sc = getSpiritSupportExtraCost(sp.name, baseSp);
          flatSum += Number(sc.flat || 0);
          const m = Number(sc.mult);
          if (Number.isFinite(m) && m > 0) multProd *= m;
        }
      }
      const leadMeta = lookupGemMeta(lead.name);
      const isMultiRes = isMultiReservationSpiritSkill(lead.name, leadMeta);
      const countN = isMultiRes ? Math.max(1, Number(lead.count || 1)) : 1;
      const perUnitSp = (baseSp > 0 || flatSum > 0)
        ? Math.max(0, Math.round((baseSp + flatSum) * multProd))
        : 0;
      const extraSp = perUnitSp - baseSp;
      const totalSp = perUnitSp * countN;
      return { baseSp, flatSum, multProd, countN, perUnitSp, extraSp, totalSp, isMultiRes };
    }

    // =========================================================================
    // GEM CATALOG & SKILLS API
    // =========================================================================
    async function fetchPobGemCatalog(force = false) {
      const eng = ctx.pobEngineStatus;
      if (!ctx.isLocalBridge || !(eng && eng.ready) || pobGemCatalogLoading) return;
      const gen = Number(eng.reloadGen || 0);
      if (!force && pobGemCatalog.length > 0 && pobGemCatalogReloadGen === gen) return;
      pobGemCatalogLoading = true;
      try {
        const res = await (await ctx.apiFetch("/api/calc/gems", { cache: "no-store" })).json();
        if (res && res.ok && Array.isArray(res.gems) && res.gems.length) {
          pobGemCatalog = res.gems;
          pobGemCatalogReloadGen = gen;
          renderPobSkillsManager();
        }
      } catch (_) {
      } finally {
        pobGemCatalogLoading = false;
      }
    }

    function lookupGemMeta(name) {
      const lo = String(name || "").trim().toLowerCase();
      if (!lo) return null;
      const exact = pobGemCatalog.find(g => g.name.toLowerCase() === lo);
      if (exact) return exact;
      if (lo.startsWith("spectre:") || lo === "bind spectre" || lo === "raise spectre") {
        return pobGemCatalog.find(g => g.name.toLowerCase().startsWith("spectre:") || g.name.toLowerCase() === "bind spectre") || null;
      }
      return null;
    }

    function gemColorOrbClass(nameOrGem, explicitColor = "") {
      const rawCol = String(
        explicitColor || (nameOrGem && typeof nameOrGem === "object" ? nameOrGem.color : "") || ""
      ).trim().toUpperCase();
      if (rawCol === "R" || rawCol === "RED") return "orb-r";
      if (rawCol === "G" || rawCol === "GREEN") return "orb-g";
      if (rawCol === "B" || rawCol === "BLUE") return "orb-b";
      if (rawCol === "W" || rawCol === "WHITE") return "orb-w";
      const name = (nameOrGem && typeof nameOrGem === "object") ? nameOrGem.name : nameOrGem;
      const lo = String(name || "").toLowerCase();
      const hit = lookupGemMeta(lo);
      if (hit && hit.color) {
        const hc = String(hit.color).trim().toUpperCase();
        if (hc === "R" || hc === "RED") return "orb-r";
        if (hc === "G" || hc === "GREEN") return "orb-g";
        if (hc === "B" || hc === "BLUE") return "orb-b";
        if (hc === "W" || hc === "WHITE") return "orb-w";
        return `orb-${hc.toLowerCase()}`;
      }
      if (/fresh clip|rapid clip|elemental armament|elemental confluence|primal|cannibalism|herbalism|vitality|efficiency|lifetap|double barrel|fire attunement|prolonged duration|persistence|stoicism|brutal|heavy|heft|rage|inspiration|meat shield|elemental army|loyalty|armour break|splinter|last gasp|flame wall|raging spirits|muster|\bexecute\b|\bstun\b|knockback|overpower|bludgeon/.test(lo)) return "orb-r";
      if (/clarity|magnified|concentrated|elemental penetration|elemental focus|mark of siphoning|prolonged electrocution|potent exposure|eternal mark|reprieve|mana leech|oisin|arcane|energy|frost bomb|spectre|skeletal|demon magus|pain offering|elemental weakness|despair|cursed ground|heightened curse|contagion|essence drain|dark effigy|convalescence|withering|feeding frenzy|controlled destruction|unleash|orb of storms/.test(lo)) return "orb-b";
      return "orb-g";
    }

    async function fetchPobSkills(force = false) {
      if (!ctx.isLocalBridge || (pobSkillsDirty && !force)) return;
      try {
        const res = await (await ctx.apiFetch("/api/calc/skills", { cache: "no-store" })).json();
        if (res && res.ok && Array.isArray(res.skills)) {
          pobSkillsDraft = JSON.parse(JSON.stringify(res.skills));
          pobSkillsCustomActive = !!res.customActive;
          pobSkillsFreshScan = !!res.freshScan;
          pobSkillsLastGroup = (typeof res.lastScannedGroup === "number") ? res.lastScannedGroup : null;
          pobSkillsDirty = false;
          if (!pobGemCatalog.length && ctx.pobEngineStatus && ctx.pobEngineStatus.ready) fetchPobGemCatalog(false);
          renderPobSkillsManager();
        }
      } catch (_) {}
    }

    async function postPobSkills(payload, toastLabel) {
      if (!ctx.isLocalBridge) return false;
      pobSkillsLoading = true;
      renderPobSkillsManager(true);
      let ok = false;
      try {
        const res = await (await ctx.apiFetch("/api/calc/skills", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify(payload)
        })).json();
        if (res && res.ok) {
          ok = true;
          const nextRev = res.stateRev ?? (res.parsedGem && res.parsedGem.stateRev);
          if (typeof nextRev === "number" && typeof ctx.advanceServerStateRev === "function") {
            ctx.advanceServerStateRev(nextRev);
            if (typeof ctx.resetHudPostCache === "function") ctx.resetHudPostCache();
          }
          if (payload && payload.parseGemRaw) pobPasteGemDraft = "";
          if (Array.isArray(res.skills)) pobSkillsDraft = JSON.parse(JSON.stringify(res.skills));
          pobSkillsCustomActive = !!res.customActive;
          pobSkillsFreshScan = !!res.freshScan;
          pobSkillsLastGroup = (typeof res.lastScannedGroup === "number") ? res.lastScannedGroup : null;
          pobSkillsDirty = false;
          if (res.sheet) ctx.pobSheet = res.sheet;
          if (typeof res.weaknessNote === "string") ctx.pobWeaknessNote = res.weaknessNote;
          const st = await (await ctx.apiFetch("/api/calc/status", { cache: "no-store" })).json().catch(() => null);
          if (st && st.ok) ctx.pobEngineStatus = st;
          ctx.invalidatePobCaches();
          ctx.renderAll();
          if (typeof ctx.refreshActiveCompareIfNeeded === "function") ctx.refreshActiveCompareIfNeeded();
          if (ctx.treeState && ctx.treeState.showNodePower) ctx.ensurePobNodePower(true);
          const dpsTxt = (res.sheet && res.sheet.metrics) ? ` · ${ctx.fmtPobNum(res.sheet.metrics.combinedDps)} DPS` : "";
          let msg = toastLabel || "Updated PoB2 skills";
          if (res.parsedGem) {
            const pg = res.parsedGem;
            if (pg.isSupport) {
              msg = `Linked ${pg.name} → ${pg.targetGroupName || "Skill"} (${pg.groupGemCount || 2} gems)`;
            } else if (pg.socketCount > 0) {
              msg = `Scanned ${pg.name} Lv${pg.level || 1} (${pg.socketCount} sockets) — Ctrl+C its supports!`;
            } else {
              msg = `Scanned ${pg.name} Lv${pg.level || 1}`;
            }
          }
          ctx.showToast(msg + dpsTxt);
        } else {
          ctx.showToast((res && res.error) || "Could not update PoB2 skills");
        }
      } catch (e) {
        ctx.showToast(`Skill update failed: ${e}`);
      } finally {
        pobSkillsLoading = false;
        renderPobSkillsManager(true);
      }
      return ok;
    }

    // =========================================================================
    // LEVEL UPGRADE ROADMAP & SKILL HELPERS
    // =========================================================================
    // Phase 0 Fix #3: Auto-mark LEVEL_UPGRADE_ROADMAP items as done when gem is already present in pobSkillsDraft!
    function getEquippedGemNameSet() {
      const names = new Set();
      const src = (Array.isArray(pobSkillsDraft) && pobSkillsDraft.length)
        ? pobSkillsDraft
        : ((ctx.pobSheet && Array.isArray(ctx.pobSheet.skills)) ? ctx.pobSheet.skills : []);
      for (const grp of src) {
        if (!grp || grp.enabled === false) continue;
        for (const gm of (grp.gems || [])) {
          if (!gm || gm.enabled === false || !gm.name) continue;
          names.add(String(gm.name).trim().toLowerCase());
        }
      }
      return names;
    }

    const ROADMAP_GEM_MATCHERS = {
      up_14_galv: ["galvanic rounds", "shockburst rounds"],
      up_14_hot: ["herald of thunder"],
      up_20_fc: ["fresh clip", "rapid clip"],
      up_22_vm: ["voltaic mark", "voltaic grenade"],
      up_31_shockburst: ["shockburst shards", "galvanic shards"],
      up_31_wind: ["wind dancer"],
      up_41_reload: ["emergency reload"],
      up_45_t4: ["rapid clip", "rapid attacks ii", "lightning exposure"],
      up_58_charge: ["charge regulation", "charge infusion"],
      up_65_t5: ["double barrel iii", "close combat ii", "elemental confluence"]
    };

    function isRoadmapItemAutoDone(it, equippedGemSet = null) {
      if (!it) return false;
      const set = equippedGemSet || getEquippedGemNameSet();
      if (!set.size) return false;
      const known = ROADMAP_GEM_MATCHERS[it.id];
      if (known && known.some(k => set.has(k))) return true;
      // Generic matcher for community guide packs (`Cut <Gem>` or exact gem names in `head`)
      if (it.kind === "skill" || it.kind === "support" || it.kind === "spirit") {
        const headLow = String(it.head || "").toLowerCase();
        for (const gName of set) {
          if (gName.length >= 5 && headLow.includes(gName)) return true;
        }
      }
      return false;
    }

    function renderLevelUpgradeRoadmap() {
      const listEl = document.getElementById("levelUpgradeList");
      const duePill = document.getElementById("upgradeDuePill");
      const tabPip = document.getElementById("skillsDueBadge");
      const mercRoadmapCard = document.getElementById("mercenaryRoadmapCard");
      if (!listEl) return;

      const roadmap = ctx.LEVEL_UPGRADE_ROADMAP;
      // Never show roadmap or due-badge count when non-ARC / no custom roadmap exists!
      if ((!isArcGuideSkillsActive() && !ctx.isCustomGuidePackActive()) || !Array.isArray(roadmap) || !roadmap.length) {
        if (tabPip) tabPip.style.display = "none";
        if (mercRoadmapCard) mercRoadmapCard.style.display = "none";
        return;
      }

      const lvl = ctx.state.level || 1;
      const filter = ctx.state.upgradeFilter || "due";
      const eqGemSet = getEquippedGemNameSet();
      const isItemDone = (it) => !!ctx.state.checkedUpgrades[it.id] || isRoadmapItemAutoDone(it, eqGemSet);
      const dueItems = [];
      const currentTierDue = [];
      for (const tier of roadmap) {
        for (const it of tier.items) {
          if (lvl >= tier.minLvl && !isItemDone(it)) {
            dueItems.push(it);
            if (lvl <= tier.maxLvl) currentTierDue.push(it);
          }
        }
      }

      if (tabPip) {
        const pipCount = currentTierDue.length > 0 ? currentTierDue.length : dueItems.length;
        if (pipCount > 0) {
          tabPip.textContent = String(pipCount);
          tabPip.style.display = "inline-flex";
        } else {
          tabPip.style.display = "none";
        }
      }

      if (duePill) {
        if (currentTierDue.length > 0) {
          duePill.className = "pill pill-amber";
          duePill.textContent = `${currentTierDue.length} NEW at Lvl ${lvl}${dueItems.length > currentTierDue.length ? ` · ${dueItems.length} total due` : ""}`;
        } else if (dueItems.length > 0) {
          duePill.className = "pill pill-amber";
          duePill.textContent = `${dueItems.length} upgrade${dueItems.length > 1 ? "s" : ""} due`;
        } else {
          const nextTier = roadmap.find(t => t.minLvl > lvl);
          duePill.className = "pill pill-green";
          duePill.textContent = nextTier ? `Caught up · Next at ${nextTier.label}` : "All Endgame Upgrades Done";
        }
      }

      // Sync filter button highlights
      const fg = document.getElementById("upgradeFilterGroup");
      if (fg) {
        fg.querySelectorAll("[data-upfilter]").forEach(b => b.classList.toggle("active", b.dataset.upfilter === filter));
      }
      const tickPastBtn = document.getElementById("tickPastUpgradesBtn");
      if (tickPastBtn) {
        const hasUntickedPast = roadmap.some(t => t.maxLvl < lvl && t.items.some(it => !isItemDone(it)));
        tickPastBtn.style.display = hasUntickedPast ? "inline-flex" : "none";
      }

      let tiersToShow = roadmap.filter(t => {
        if (filter === "upcoming") return t.minLvl > lvl;
        if (filter === "due") return lvl >= t.minLvl && t.items.some(it => !isItemDone(it));
        return true;
      });
      // In "Due Now", put the current active level bracket at the VERY TOP so the popup you just got is front-and-center!
      if (filter === "due") {
        tiersToShow = [...tiersToShow].sort((a, b) => {
          const aCur = (lvl >= a.minLvl && lvl <= a.maxLvl) ? 1 : 0;
          const bCur = (lvl >= b.minLvl && lvl <= b.maxLvl) ? 1 : 0;
          if (aCur !== bCur) return bCur - aCur;
          return b.minLvl - a.minLvl;
        });
      }

      if (!tiersToShow.length) {
        const nextTier = roadmap.find(t => t.minLvl > lvl);
        listEl.innerHTML = `<div class="up-empty"><b>All caught up at Level ${lvl}!</b> ${nextTier ? `Next skill/build upgrade unlocks at <b>${ctx.escHtml(nextTier.label)} — ${ctx.escHtml(nextTier.title)}</b>.` : "Every build upgrade milestone is complete."}</div>`;
        return;
      }

      const TAG_LABEL = { skill: "Skill Gem", support: "Support", spirit: "Spirit Buff", gear: "Gear / Link", asc: "Ascendancy" };
      listEl.innerHTML = tiersToShow.map(tier => {
        const isCurrent = lvl >= tier.minLvl && lvl <= tier.maxLvl;
        const isUpcoming = lvl < tier.minLvl;
        const allDone = tier.items.every(it => isItemDone(it));
        const badgeHtml = isCurrent
          ? `<span class="pill pill-amber pill-xs">NEW AT YOUR LEVEL (Lvl ${lvl})</span>`
          : isUpcoming
            ? `<span class="pill pill-xs">Unlocks in ${tier.minLvl - lvl} lvl${tier.minLvl - lvl > 1 ? "s" : ""}</span>`
            : allDone
              ? `<span class="pill pill-green pill-xs">Done</span>`
              : `<span class="pill pill-blue pill-xs">Earlier Step</span>`;

        return `<div class="up-tier ${isCurrent ? "is-current" : ""} ${allDone ? "is-done" : ""}">
          <div class="up-tier-hdr">
            <div class="up-tier-left">
              <span class="up-lvl-badge">${ctx.escHtml(tier.label)}</span>
              <span class="up-tier-title">${ctx.escHtml(tier.title)}</span>
            </div>
            ${badgeHtml}
          </div>
          <div class="up-items">
            ${tier.items.map(it => {
              const autoDone = isRoadmapItemAutoDone(it, eqGemSet);
              const checked = !!ctx.state.checkedUpgrades[it.id] || autoDone;
              return `<label class="up-row ${checked ? "done" : ""}">
                <input type="checkbox" data-upid="${ctx.escHtml(it.id)}" ${checked ? "checked" : ""} />
                <div class="up-row-body">
                  <div class="up-row-head">
                    <span class="up-tag ${ctx.escHtml(it.kind)}">${ctx.escHtml(TAG_LABEL[it.kind] || it.kind)}</span>
                    <span>${ctx.escHtml(it.head)}</span>
                    ${autoDone ? `<span class="pill pill-green pill-xs" title="Auto-detected in your live PoB2 Skills">${ctx.ico("check")} Auto</span>` : ""}
                  </div>
                  <div class="up-row-note">${ctx.formatSafeGuideText(it.note)}</div>
                </div>
              </label>`;
            }).join("")}
          </div>
        </div>`;
      }).join("");

      listEl.querySelectorAll("input[data-upid]").forEach(cb => {
        cb.onchange = () => {
          ctx.state.checkedUpgrades[cb.dataset.upid] = cb.checked;
          ctx.saveState();
          renderLevelUpgradeRoadmap();
        };
      });
    }

    function findPrimaryClearSkillGroupIndex(groups) {
      if (!Array.isArray(groups) || !groups.length) return -1;
      let idx = groups.findIndex(g => g && g.enabled !== false && g.role === "clear" && Array.isArray(g.gems) && g.gems[0]);
      if (idx >= 0) return idx;
      const sheetClear = String((ctx.pobSheet && ctx.pobSheet.clearSkillName) || "").trim().toLowerCase();
      if (sheetClear) {
        idx = groups.findIndex(g => g && g.enabled !== false && Array.isArray(g.gems) && g.gems[0] && String(g.gems[0].name || "").trim().toLowerCase() === sheetClear);
        if (idx >= 0) return idx;
      }
      idx = groups.findIndex(g => {
        if (!g || g.enabled === false || !Array.isArray(g.gems) || !g.gems[0]) return false;
        const nm = g.gems[0].name || "";
        const meta = lookupGemMeta(nm);
        return g.role !== "buff" && !(meta && meta.isSpirit) && getBaseSpiritCostForSkillName(nm) === 0;
      });
      if (idx >= 0) return idx;
      return groups.findIndex(g => g && Array.isArray(g.gems) && g.gems[0]);
    }

    function findSpiritBuffForClarity(groups) {
      if (!Array.isArray(groups) || !groups.length) return { idx: -1, hasClarityAnywhere: false, buffName: "" };
      let hasClarityAnywhere = false;
      let candidateIdx = -1;
      let candidateName = "";
      groups.forEach((g, gi) => {
        if (!g || g.enabled === false || !Array.isArray(g.gems) || !g.gems[0]) return;
        const leadName = g.gems[0].name || "";
        const meta = lookupGemMeta(leadName);
        const isSpBuff = g.role === "buff" || !!(meta && meta.isSpirit) || getBaseSpiritCostForSkillName(leadName) > 0;
        if (!isSpBuff) return;
        if (g.gems.some((gm, idx) => idx > 0 && gm && gm.enabled !== false && /\bclarity\b/i.test(gm.name || ""))) {
          hasClarityAnywhere = true;
        }
        if (candidateIdx < 0 && !/virtuous barrier/i.test(leadName) && g.gems.length < 6) {
          candidateIdx = gi;
          candidateName = leadName;
        }
      });
      return { idx: candidateIdx, hasClarityAnywhere, buffName: candidateName };
    }

    async function swapEleArmamentToEfficiency(tierName = null) {
      if (!Array.isArray(pobSkillsDraft) || !pobSkillsDraft.length) {
        await fetchPobSkills(true);
      }
      if ((!Array.isArray(pobSkillsDraft) || !pobSkillsDraft.length) && ctx.pobSheet && Array.isArray(ctx.pobSheet.skills) && ctx.pobSheet.skills.length) {
        pobSkillsDraft = JSON.parse(JSON.stringify(ctx.pobSheet.skills));
      }
      const groups = Array.isArray(pobSkillsDraft) ? pobSkillsDraft : [];
      if (!groups.length) {
        ctx.showToast("Wait for PoB2 skills to load before swapping supports.");
        return;
      }
      const curLvl = Number((ctx.pobSheet && ctx.pobSheet.level) || ctx.state.level || 1);
      const targetEff = tierName || (curLvl >= 45 ? "Efficiency II" : "Efficiency I");
      const gi = findPrimaryClearSkillGroupIndex(groups);
      if (gi < 0) return;
      const grp = groups[gi];
      if (!grp || !Array.isArray(grp.gems) || !grp.gems.length) return;
      const leadName = grp.gems[0].name || grp.label || "Main Skill";
      const existingEffIdx = grp.gems.findIndex((gm, idx) => idx > 0 && /^efficiency\b/i.test(gm.name || ""));
      const eleIdx = grp.gems.findIndex((gm, idx) => idx > 0 && /elemental armament|elemental confluence|primal armament/i.test(gm.name || ""));
      let actionMsg = "";
      if (existingEffIdx > 0) {
        const oldName = grp.gems[existingEffIdx].name;
        if (oldName.toLowerCase() === targetEff.toLowerCase()) {
          ctx.showToast(`${targetEff} is already socketed on ${leadName}.`);
          return;
        }
        grp.gems[existingEffIdx].name = targetEff;
        actionMsg = `Upgraded ${oldName} → ${targetEff} on ${leadName}`;
      } else if (eleIdx > 0) {
        const oldName = grp.gems[eleIdx].name;
        grp.gems[eleIdx].name = targetEff;
        actionMsg = `Swapped ${oldName} → ${targetEff} on ${leadName}`;
      } else if (grp.gems.length < 6) {
        grp.gems.push({ name: targetEff, level: 1, quality: 0, enabled: true, count: 1 });
        actionMsg = `Linked ${targetEff} → ${leadName}`;
      } else {
        // Never silently overwrite the 6th support on a full 6-link skill when Elemental Armament isn't present!
        if (ctx.state.activeTab !== "skills") ctx.setTab("skills");
        skillsViewFilter = "all";
        renderPobSkillsManager(true);
        requestAnimationFrame(() => {
          const row = document.querySelector(`.poe2-skill-row[data-skill-gi="${gi}"]`);
          if (row) {
            row.scrollIntoView({ behavior: "smooth", block: "center" });
            row.style.borderColor = "var(--gold-bright, #e8c57b)";
            setTimeout(() => { row.style.borderColor = ""; }, 1800);
          }
        });
        ctx.showToast(`${leadName} already has 5 supports linked — remove one support to socket ${targetEff}.`);
        return;
      }
      const cleaned = sanitizeSkillDraftForSave(groups);
      postPobSkills({ skills: cleaned }, actionMsg);
    }

    const SKILL_NAME_ALIASES_GLOBAL = {
      "galvanic shards": "galvanic rounds",
      "shockburst rounds": "shockburst shards",
      "rapid clip": "fresh clip",
      "martial tempo": "rapid attacks",
      "inspiration": "efficiency",
      "arcane tempo": "rapid casting",
      "elemental confluence": "elemental armament",
      "primal armament": "elemental armament",
      "scattershot": "multishot",
      "concentrated effect": "concentrated area",
      "persistence": "prolonged duration",
      "splinter": "armour break",
      "fire infusion": "fire attunement",
      "cold infusion": "cold attunement",
      "lightning infusion": "lightning attunement",
      "summon demon magus": "demon magus",
      "summon raging spirits": "raging spirits",
      "bind spectre": "spectre",
      "raise spectre": "spectre",
      "spectre: {0}": "spectre",
    };

    const ROMAN_TIER_VALUES = { i: 1, ii: 2, iii: 3, iv: 4, v: 5 };

    function normGemNameGlobal(nm) {
      return String(nm || "").trim().replace(/[\u2018\u2019]/g, "'").toLowerCase().replace(/\s+/g, " ");
    }

    function parseGemRomanTierGlobal(nm) {
      const lo = normGemNameGlobal(nm);
      const m = lo.match(/\s+(i|ii|iii|iv|v)$/);
      return m ? (ROMAN_TIER_VALUES[m[1]] || 0) : 0;
    }

    function isSpectreSkillNameGlobal(nm) {
      const lo = normGemNameGlobal(nm);
      return lo.startsWith("spectre:") || lo === "bind spectre" || lo === "raise spectre";
    }

    function isActiveMinionSkillNameGlobal(nm, meta = null) {
      const lo = normGemNameGlobal(nm);
      if (!lo || /^cast on\b/.test(lo)) return false;
      if (isSpectreSkillNameGlobal(lo)) return true;
      if (/\b(skeleton|skeletal|spectre|zombie|raging spirits?|golem|companion|unearth|wolf pack|cackling companions?|demon magus)\b/i.test(lo)) return true;
      return Boolean(meta && /\bminion\b/i.test(meta.tags || "") && !/\bmeta\b|\btrigger\b/i.test(meta.tags || ""));
    }

    function isMultiReservationSpiritSkill(nm, meta = null) {
      const lo = normGemNameGlobal(nm);
      if (!lo || /^cast on\b/.test(lo)) return false;
      // Raging Spirits reserves a flat 30 Spirit total (NOT MultipleReservation), even when count > 1 for DPS!
      if (/\braging spirits?\b/i.test(lo)) return false;
      if (isSpectreSkillNameGlobal(lo)) return true;
      if (/\b(skeleton|skeletal|spectre|companion|cackling companions?|demon magus)\b/i.test(lo)) return true;
      return Boolean(meta && typeof meta.tags === "string" && /\bmultiple.?reservation\b/i.test(meta.tags));
    }

    function isCountableSkillNameGlobal(nm, lead = null, meta = null) {
      const lo = normGemNameGlobal(nm);
      if (!lo || /^cast on\b/.test(lo)) return false;
      if (isActiveMinionSkillNameGlobal(lo, meta)) return true;
      if (lead && lead.skillMinion) return true;
      if (/\b(totem|ballista|dark effigy|mortar cannon)\b/i.test(lo)) return true;
      return Boolean(meta && /\b(minion|totem)\b/i.test(meta.tags || "") && !/\bmeta\b|\btrigger\b/i.test(meta.tags || ""));
    }

    function canonicalSkillKeyGlobal(nm) {
      const lo = normGemNameGlobal(nm);
      if (!lo) return "";
      if (isSpectreSkillNameGlobal(lo)) return "spectre";
      return SKILL_NAME_ALIASES_GLOBAL[lo] || lo;
    }

    function gemBaseFamilyGlobal(nm) {
      const lo = normGemNameGlobal(nm);
      if (!lo) return "";
      const stripped = lo.replace(/\s+(i|ii|iii|iv|v)$/i, "").trim();
      return SKILL_NAME_ALIASES_GLOBAL[lo] || SKILL_NAME_ALIASES_GLOBAL[stripped] || stripped;
    }

    function isSupportSatisfyingTargetGlobal(equippedName, targetName) {
      const eqNorm = normGemNameGlobal(equippedName);
      const tgNorm = normGemNameGlobal(targetName);
      if (!eqNorm || !tgNorm) return false;
      if (eqNorm === tgNorm) return true;
      if (gemBaseFamilyGlobal(eqNorm) !== gemBaseFamilyGlobal(tgNorm)) return false;
      const eqTier = parseGemRomanTierGlobal(eqNorm);
      const tgTier = parseGemRomanTierGlobal(tgNorm);
      if (tgTier === 0) return true;
      return eqTier >= tgTier;
    }

    function sanitizeGemForSave(gm) {
      const out = {
        ...gm,
        name: String((gm && gm.name) || "").trim(),
        level: Math.max(0, Math.min(40, Number((gm && gm.level) || 0))),
        quality: Math.max(0, Math.min(30, Number((gm && gm.quality) || 0))),
        enabled: gm && gm.enabled !== false,
        count: Math.max(1, Math.min(30, Math.round(Number((gm && gm.count) || 1))))
      };
      if (gm && typeof gm.skillMinion === "string" && gm.skillMinion.trim()) {
        out.skillMinion = gm.skillMinion.trim();
      }
      if (gm && gm.skillMinionSkill != null && gm.skillMinionSkill !== "" && Number.isFinite(Number(gm.skillMinionSkill))) {
        out.skillMinionSkill = Number(gm.skillMinionSkill);
      }
      return out;
    }

    function sanitizeSkillDraftForSave(rawDraft) {
      return (Array.isArray(rawDraft) ? rawDraft : [])
        .map(g => {
          const cleanGems = (Array.isArray(g && g.gems) ? g.gems : [])
            .filter(gm => (gm && gm.name ? String(gm.name).trim().length > 0 : false))
            .map(sanitizeGemForSave);
          return {
            ...g,
            label: (cleanGems[0] && cleanGems[0].name) || (g && g.label) || "",
            gems: cleanGems
          };
        })
        .filter(g => g.gems.length > 0);
    }

    function inferTargetSkillRoleGlobal(grp, leadName) {
      if (grp && grp.isMain) return "clear";
      if (grp && grp.isBoss) return "boss";
      const meta = lookupGemMeta(leadName);
      if ((meta && meta.isSpirit) || getBaseSpiritCostForSkillName(leadName) > 0) return "buff";
      return grp && grp.includeInFullDPS ? "clear" : "";
    }

    function convertRawTargetSkillsGlobal(rawList) {
      const out = [];
      const seen = new Set();
      for (const grp of (Array.isArray(rawList) ? rawList : [])) {
        if (!grp || grp.enabled === false || !Array.isArray(grp.gems) || !grp.gems.length) continue;
        const enabledGems = grp.gems.filter(g => g && g.enabled !== false && String(g.name || "").trim());
        if (!enabledGems.length) continue;
        const lead = enabledGems[0];
        const cname = String(lead.name || "").trim();
        const dedupKey = `${cname.toLowerCase()}|${enabledGems.slice(1).map(x => String(x.name || "").toLowerCase()).join(",")}`;
        if (seen.has(dedupKey)) continue;
        seen.add(dedupKey);
        const targetSups = enabledGems.slice(1).map(sp => ({
          name: String(sp.name || "").trim(),
          level: Number(sp.level || 1),
          quality: Number(sp.quality || 0),
          count: Math.max(1, Math.round(Number(sp.count || 1))),
          minLevel: 1,
          note: ""
        }));
        const role = inferTargetSkillRoleGlobal(grp, cname);
        const ws = Number(grp.weaponSet || 0);
        const lbl = String(grp.label || "").trim();
        const leadCount = Math.max(1, Math.min(30, Math.round(Number(lead.count || 1))));
        const leadMinion = (typeof lead.skillMinion === "string" && lead.skillMinion.trim())
          ? lead.skillMinion.trim()
          : ((typeof grp.skillMinion === "string" && grp.skillMinion.trim()) ? grp.skillMinion.trim() : "");
        const rawMinionSkill = lead.skillMinionSkill != null ? lead.skillMinionSkill : grp.skillMinionSkill;
        const leadMinionSkill = (rawMinionSkill != null && rawMinionSkill !== "" && Number.isFinite(Number(rawMinionSkill)))
          ? Number(rawMinionSkill) : null;
        out.push({
          name: cname,
          label: lbl && lbl.toLowerCase() !== cname.toLowerCase() ? lbl : "",
          canonicalKey: canonicalSkillKeyGlobal(cname),
          keyHint: ws === 1 ? "Set I" : (ws === 2 ? "Set II" : ""),
          role,
          weaponSet: ws,
          level: Number(lead.level || 0),
          quality: Number(lead.quality || 0),
          count: leadCount,
          skillMinion: leadMinion || undefined,
          skillMinionSkill: leadMinionSkill != null ? leadMinionSkill : undefined,
          rank: grp.isMain ? 1 : (grp.includeInFullDPS ? 2 : (role === "buff" ? 8 : 5)),
          supports: targetSups
        });
      }
      out.sort((a, b) => a.rank - b.rank);
      return out;
    }

    function computeTargetGemsOverviewStats() {
      const intel = ctx.getActiveTargetIntel();
      const rawTargetList = Array.isArray(intel.skills) ? intel.skills : [];
      if (!rawTargetList.length) return null;
      const targetEntries = convertRawTargetSkillsGlobal(rawTargetList);
      if (!targetEntries.length) return null;

      const byExactList = new Map();
      const byKeyList = new Map();
      targetEntries.forEach((entry, idx) => {
        entry._tIdx = idx;
        const ex = normGemNameGlobal(entry.name);
        if (!byExactList.has(ex)) byExactList.set(ex, []);
        byExactList.get(ex).push(entry);
        if (entry.canonicalKey) {
          if (!byKeyList.has(entry.canonicalKey)) byKeyList.set(entry.canonicalKey, []);
          byKeyList.get(entry.canonicalKey).push(entry);
        }
      });

      const groups = Array.isArray(pobSkillsDraft) && pobSkillsDraft.length
        ? pobSkillsDraft
        : ((ctx.pobSheet && Array.isArray(ctx.pobSheet.skills)) ? ctx.pobSheet.skills : []);
      const matchedTargetIndices = new Set();
      const matchByGi = new Map();

      // Pass 1: Exact normalized name matches first (keeps multi-Spectres distinct!)
      groups.forEach((grp, gi) => {
        const allGems = Array.isArray(grp && grp.gems) ? grp.gems : [];
        const leadName = (allGems[0] && allGems[0].name) ? String(allGems[0].name).trim() : "";
        if (!leadName) return;
        const exList = byExactList.get(normGemNameGlobal(leadName));
        if (exList && exList.length) {
          const picked = exList.find(e => !matchedTargetIndices.has(e._tIdx)) || exList[0];
          matchedTargetIndices.add(picked._tIdx);
          matchByGi.set(gi, picked);
        }
      });

      // Pass 2: Canonical key fallback (aliases / alternate Spectre species)
      groups.forEach((grp, gi) => {
        if (matchByGi.has(gi)) return;
        const allGems = Array.isArray(grp && grp.gems) ? grp.gems : [];
        const leadName = (allGems[0] && allGems[0].name) ? String(allGems[0].name).trim() : "";
        if (!leadName) return;
        const ck = canonicalSkillKeyGlobal(leadName);
        const kList = ck ? byKeyList.get(ck) : null;
        if (kList && kList.length) {
          const picked = kList.find(e => !matchedTargetIndices.has(e._tIdx)) || kList[0];
          matchedTargetIndices.add(picked._tIdx);
          matchByGi.set(gi, picked);
        }
      });

      let supportChanges = 0;
      let offTargetSkills = 0;

      groups.forEach((grp, gi) => {
        const allGems = Array.isArray(grp && grp.gems) ? grp.gems : [];
        const leadName = (allGems[0] && allGems[0].name) ? String(allGems[0].name).trim() : "";
        if (!leadName) return;
        const gm = matchByGi.get(gi) || null;
        if (!gm) {
          offTargetSkills++;
          return;
        }
        const activeSups = allGems.slice(1).filter(s => s && s.name && s.enabled !== false);
        const targetSups = gm.supports || [];
        const targetSupNames = new Set(targetSups.map(s => normGemNameGlobal(s.name)));
        const targetByFam = new Map(targetSups.map(s => [gemBaseFamilyGlobal(s.name), s]));
        const eqSupNames = new Set(activeSups.map(s => normGemNameGlobal(s.name)));
        const eqFams = new Set(activeSups.map(s => gemBaseFamilyGlobal(s.name)));
        const missingSups = targetSups.filter(s => !eqSupNames.has(normGemNameGlobal(s.name)) && !eqFams.has(gemBaseFamilyGlobal(s.name))).length;
        let wrongSups = 0, upgSups = 0;
        for (const s of activeSups) {
          const sLo = normGemNameGlobal(s.name);
          const famT = targetByFam.get(gemBaseFamilyGlobal(s.name));
          const isSat = targetSupNames.has(sLo) || (famT && isSupportSatisfyingTargetGlobal(s.name, famT.name));
          if (!isSat) {
            if (famT) upgSups++;
            else wrongSups++;
          }
        }
        supportChanges += missingSups + wrongSups + upgSups;
      });

      const matchedSkills = Math.min(targetEntries.length, matchedTargetIndices.size);
      const missingSkills = Math.max(0, targetEntries.length - matchedSkills);
      return {
        totalTargetSkills: targetEntries.length,
        matchedSkills,
        missingSkills,
        supportChanges,
        offTargetSkills
      };
    }

    // =========================================================================
    // LIVE PoB2 G-MENU SKILLS MANAGER
    // =========================================================================
    function renderPobSkillsManager(forceRender = false) {
      const body = document.getElementById("pobSkillsBody");
      const pill = document.getElementById("pobSkillsStatusPill");
      const pillTxt = document.getElementById("pobSkillsStatusText");
      const hint = document.getElementById("pobSkillsSummaryHint");
      if (!body) return;

      const groups = Array.isArray(pobSkillsDraft) ? pobSkillsDraft : [];
      const syncSkillsStatusPill = () => {
        if (pill) {
          const eng = ctx.pobEngineStatus;
          const ready = !!(eng && eng.ready);
          pill.classList.toggle("is-on", ready && !pobSkillsLoading && !pobSkillsFreshScan);
          pill.classList.toggle("is-off", !ready);
          if (pillTxt) {
            if (!ready) pillTxt.textContent = "PoB2 Booting";
            else if (pobSkillsLoading) pillTxt.textContent = "Syncing…";
            else if (pobSkillsFreshScan) pillTxt.textContent = "Ready to Scan";
            else if (pobSkillsCustomActive) pillTxt.textContent = "Custom · PoB2 Live";
            else pillTxt.textContent = "PoB2 Live";
          }
        }
      };
      syncSkillsStatusPill();
      if (hint) {
        const clearGrp = groups.find(g => g.role === "clear") || groups[0];
        const leadGem = clearGrp && clearGrp.gems && clearGrp.gems[0];
        hint.textContent = leadGem
          ? `${leadGem.name} (Lv ${leadGem.level || "auto"}${leadGem.quality ? ` / ${leadGem.quality}%` : ""}) · ${groups.length} skill groups`
          : "Edit gem levels, quality, weapon sets, or paste Ctrl+C gems";
      }

      // MEDIUM-7 fix: do NOT tear down DOM / steal focus during background renderAll() while user is typing inside!
      const existingPaste = document.getElementById("pasteGemRawInput");
      if (existingPaste) pobPasteGemDraft = existingPaste.value;
      if (!forceRender && document.activeElement && body.contains(document.activeElement)) {
        return;
      }

      // Sync sleek glass header Clear All / Contextual Reset button
      const hdrClearBtn = document.getElementById("clearScanSkillsBtn");
      const hdrResetBtn = document.getElementById("resetPobSkillsBtn");
      const pobImport = ctx.pobImportState;
      const hasImpNow = Boolean(pobImport && pobImport.nodes && pobImport.nodes.size > 0);
      const hasGuideNow = ctx.hasActiveGuidePack() || isArcGuideSkillsActive();
      if (hdrClearBtn) {
        hdrClearBtn.disabled = !!pobSkillsLoading;
        hdrClearBtn.onclick = (e) => {
          const doClear = () => postPobSkills({ clearForScan: true }, "Cleared all skills — add your real gems using the picker below or F6 Ctrl+C!");
          if (groups.length > 0 && !pobSkillsFreshScan) {
            ctx.confirmTwice(e.currentTarget, "Clear All", doClear);
          } else {
            doClear();
          }
        };
      }
      if (hdrResetBtn) {
        const resetLbl = hasImpNow ? "Reset to Imported" : (hasGuideNow ? "Reset to Guide" : "Clear Skills");
        hdrResetBtn.style.display = (pobSkillsCustomActive || pobSkillsFreshScan) ? "inline-flex" : "none";
        if (hdrResetBtn.dataset.confirming !== "1") hdrResetBtn.textContent = resetLbl;
        hdrResetBtn.title = hasImpNow
          ? "Revert custom skill edits back to your imported character build"
          : (hasGuideNow ? "Revert custom skill edits back to the active Guide Pack" : "Clear custom skills");
        hdrResetBtn.disabled = !!pobSkillsLoading;
        hdrResetBtn.onclick = (e) => ctx.confirmTwice(e.currentTarget, resetLbl, () => {
          if (!hasImpNow && !hasGuideNow) {
            postPobSkills({ clearForScan: true }, "Cleared custom skills");
          } else {
            postPobSkills({ reset: true }, hasImpNow ? "Reset skills to imported build" : "Reset skills to guide build");
          }
        });
      }

      const engNow = ctx.pobEngineStatus;
      const sheetNow = ctx.pobSheet;
      if (!(engNow && engNow.ready) && !groups.length) {
        body.innerHTML = `<div class="muted" style="font-size:12px;">Waiting for embedded Path of Building 2 engine to load active skills…</div>`;
        renderSkillsInspectorRail({
          groups: [],
          spInfo: ctx.getStrictSpiritInfo(sheetNow),
          manaInfo: ctx.getManaSustainInfo(sheetNow),
          clearNameForMana: "Main Skill",
          curLvl: Number(ctx.state.level || 1),
          hasEff1: false,
          hasEff2: false,
          clarityTarget: { idx: -1, hasClarityAnywhere: false, buffName: "" }
        });
        return;
      }
      if (engNow && engNow.ready && !pobGemCatalog.length && !pobGemCatalogLoading) {
        fetchPobGemCatalog(false);
      }

      const isBuiltInGrantedSkill = (nm) => /^(crossbow shot|bow shot|quarterstaff strike|mace strike|spear stab|staff strike|wand shot|unarmed|default attack|empower medallion|virtuous barrier)\b/i.test(String(nm || "").trim());

      const activeCatalogCnt = pobGemCatalog.filter(g => !g.isSupport).length;
      const supportCatalogCnt = pobGemCatalog.filter(g => g.isSupport).length;
      const curLvl = Number((sheetNow && sheetNow.level) || ctx.state.level || 1);
      const defaultGemLvl = maxGemLvlForChar(curLvl);
      const arcMerc = isArcGuideSkillsActive();

      // Strict PoE 2 Spirit headroom (computed early so Herald 100-Sp vs 120-Sp target supports stay accurate!)
      const spInfo = ctx.getStrictSpiritInfo(sheetNow);
      const spiritTotal = spInfo.total;
      const spiritFree = spInfo.free;
      const spiritUsed = spInfo.used;
      const spiritPct = spiritTotal > 0 ? Math.min(100, Math.round((spiritUsed / spiritTotal) * 100)) : (spiritUsed > 0 ? 100 : 0);
      const spiritOver = spInfo.overcap;
      const liveAscName = String((sheetNow && sheetNow.ascendancyName) || ctx.state.charClass || "").toLowerCase();
      const isGemlingAsc = liveAscName.includes("gemling");

      const isSpectreSkillName = isSpectreSkillNameGlobal;
      const canonicalSkillKey = canonicalSkillKeyGlobal;
      const gemBaseFamily = gemBaseFamilyGlobal;
      const convertRawTargetSkills = convertRawTargetSkillsGlobal;

      // Build universal Target Skill map from Priority 1: Active Target Intel (Target Build or Guide Target Bundle), Priority 2: Bundled ARC Mercenary Guide
      const skillsIntel = ctx.getActiveTargetIntel();
      const guideTargetsByExact = new Map();
      const guideTargetsByKey = new Map();
      const guideOrderedSkills = [];
      let targetPlanSourceLabel = "";
      let isUniversalTargetPlan = false;

      const registerTargetEntries = (entries) => {
        for (const entry of entries) {
          entry._targetIdx = guideOrderedSkills.length;
          const ex = normGemNameGlobal(entry.name);
          if (!guideTargetsByExact.has(ex)) guideTargetsByExact.set(ex, []);
          guideTargetsByExact.get(ex).push(entry);
          if (entry.canonicalKey) {
            if (!guideTargetsByKey.has(entry.canonicalKey)) guideTargetsByKey.set(entry.canonicalKey, []);
            guideTargetsByKey.get(entry.canonicalKey).push(entry);
          }
          guideOrderedSkills.push(entry);
        }
      };

      const liveBuild = ctx.liveBuildData;
      const guidePack = ctx.activeGuidePack;
      if (Array.isArray(skillsIntel.skills) && skillsIntel.skills.length > 0) {
        isUniversalTargetPlan = true;
        targetPlanSourceLabel = (skillsIntel.activeSkillSet && skillsIntel.activeSkillSet.title && skillsIntel.skillSets.length > 1)
          ? `${skillsIntel.sourceLabel} · ${skillsIntel.activeSkillSet.title}`
          : (skillsIntel.sourceLabel || "Target Build");
        registerTargetEntries(convertRawTargetSkills(skillsIntel.skills));
      } else if (arcMerc && liveBuild && liveBuild.ok && Array.isArray(liveBuild.skills)) {
        targetPlanSourceLabel = (guidePack && guidePack.name) || "ARC Overdrive v2.2";
        const SK_PRIO = {
          SkillGemShockburstRounds: { rank: 1, keyHint: "RMB", role: "clear" },
          SkillGemGalvanicShards: { rank: 2, keyHint: "E", role: "boss" },
          SkillGemVoltaicGrenade: { rank: 3, keyHint: "Q", role: "" },
          SkillGemVoltaicMark: { rank: 4, keyHint: "W", role: "" },
          SkillGemEmergencyReload: { rank: 5, keyHint: "R", role: "" },
          SkillGemHeraldOfThunder: { rank: 6, keyHint: "30 Sp", role: "buff" },
          SkillGemWindDancer: { rank: 7, keyHint: "30 Sp", role: "buff" },
          SkillGemCombatFrenzy: { rank: 8, keyHint: "30 Sp", role: "buff" },
          SkillGemChargeInfusion: { rank: 9, keyHint: "30 Sp", role: "buff" },
          SkillGemAscendancyVirtuousBarrier: { rank: 10, keyHint: "0 Sp", role: "buff" },
        };
        const arcEntries = [];
        for (const sk of liveBuild.skills) {
          if (curLvl < sk.minLevel || curLvl > sk.maxLevel) continue;
          const kid = String(sk.id || "").split("/").pop();
          if (curLvl >= 14 && /PermafrostBolts|FragmentationRounds|FrostBomb/.test(kid)) continue;
          const cname = ctx.prettyGemName(sk.id);
          const targetSups = (sk.supports || [])
            .filter(sp => curLvl >= sp.minLevel && curLvl <= sp.maxLevel)
            .map(sp => {
              let sname = ctx.prettyGemName(sp.id);
              let snote = ctx.stripBuildMarkup(sp.text);
              // At 120+ Spirit Overdrive on Herald of Thunder, swap <120-Sp Clarity II / Cannibalism I
              // targets to 0-Sp Blue Elemental Penetration & 0-Sp Red Execute II so 10R=10G=10B holds!
              if (kid === "SkillGemHeraldOfThunder" && curLvl >= 65 && spiritTotal >= 120) {
                if (/^clarity/i.test(sname)) {
                  sname = "Elemental Penetration";
                  snote = "BLUE (0 Sp · 120+ Sp swap for Clarity II — preserves exact 10B triple-tie!)";
                } else if (/^cannibalism/i.test(sname)) {
                  sname = "Execute II";
                  snote = "RED (0 Sp · 120+ Sp swap for Cannibalism I — preserves exact 10R triple-tie!)";
                }
              }
              return { name: sname, minLevel: sp.minLevel, note: snote };
            });
          const isOverdriveSpiritGated = (kid === "SkillGemCombatFrenzy" || kid === "SkillGemChargeInfusion") && spiritTotal < 120;
          arcEntries.push({
            name: cname,
            label: isOverdriveSpiritGated ? "Requires 120+ Spirit" : "",
            canonicalKey: canonicalSkillKey(cname),
            keyHint: (SK_PRIO[kid] && SK_PRIO[kid].keyHint) || "",
            role: (SK_PRIO[kid] && SK_PRIO[kid].role) || "",
            weaponSet: 0,
            level: 0,
            quality: kid === "SkillGemGalvanicShards" || kid === "SkillGemVoltaicMark" || kid === "SkillGemShockburstRounds" ? 20 : 0,
            spiritGated: isOverdriveSpiritGated ? 120 : 0,
            rank: (SK_PRIO[kid] && SK_PRIO[kid].rank) || 50,
            supports: targetSups
          });
        }
        arcEntries.sort((a, b) => a.rank - b.rank);
        registerTargetEntries(arcEntries);
      }

      const hasTargetSkills = guideOrderedSkills.length > 0;
      const findTargetForSkill = (leadName) => {
        if (!hasTargetSkills || !showGuideTargetsInGPanel) return null;
        const lo = normGemNameGlobal(leadName);
        if (!lo) return null;
        const exList = guideTargetsByExact.get(lo);
        if (exList && exList.length) return exList[0];
        const kList = guideTargetsByKey.get(canonicalSkillKey(lo));
        return (kList && kList.length) ? kList[0] : null;
      };

      // Tally live equipped support colors using authoritative PoB2 gem.color (for Gemling Gem Studded / Gem Enthusiast)
      let cntG = 0, cntR = 0, cntB = 0;
      const equippedLeadNames = new Set();
      const equippedLeadKeys = new Set();
      let hasCombatFrenzyOn = false;
      let hasChargeRegOn = false;
      let hasHeraldOn = false;
      let hasWindDancerOn = false;
      let hasClarityOn = false;
      let hasCannibalismOn = false;
      for (const grp of groups) {
        const gems = Array.isArray(grp.gems) ? grp.gems : [];
        const leadNm = (gems[0] && gems[0].name) || "";
        if (leadNm) {
          const leadLo = normGemNameGlobal(leadNm);
          equippedLeadNames.add(leadLo);
          const ck = canonicalSkillKey(leadNm);
          if (ck) equippedLeadKeys.add(ck);
          if (grp.enabled !== false) {
            if (leadLo.includes("combat frenzy")) hasCombatFrenzyOn = true;
            if (leadLo.includes("charge regulation") || leadLo.includes("charge infusion")) hasChargeRegOn = true;
            if (leadLo.includes("herald of thunder")) hasHeraldOn = true;
            if (leadLo.includes("wind dancer")) hasWindDancerOn = true;
          }
        }
        if (grp.enabled === false) continue;
        for (const sp of gems.slice(1)) {
          if (!sp || !sp.name || sp.enabled === false) continue;
          const spMeta = lookupGemMeta(sp.name);
          if (sp.isSupport === false || (spMeta && spMeta.isSupport === false)) continue;
          const spLo = sp.name.toLowerCase();
          if (spLo.startsWith("clarity")) hasClarityOn = true;
          if (spLo.startsWith("cannibalism")) hasCannibalismOn = true;
          const oc = gemColorOrbClass(sp);
          if (oc === "orb-r") cntR++;
          else if (oc === "orb-b") cntB++;
          else if (oc === "orb-g") cntG++;
        }
      }

      // Precompute full target gem diff across every equipped skill row for banner + right rail!
      let diffMatchedSkills = 0;
      let diffOffTargetSkills = 0;
      let diffWrongSupsTotal = 0;
      let diffMissingSupsTotal = 0;
      let diffUpgradeSupsTotal = 0;
      let firstMismatchGi = -1;
      let firstOffTargetGi = -1;
      const mismatchSkillNames = [];
      const offTargetSkillNames = [];
      const rowDiffByGi = new Map();
      const matchedTargetIndices = new Set();

      if (hasTargetSkills && showGuideTargetsInGPanel) {
        // Two-pass target assignment: exact normalized name first (distinct multi-Spectres), then canonical fallback!
        const assignedTargetByGi = new Map();
        groups.forEach((grp, gi) => {
          const allGems = Array.isArray(grp.gems) ? grp.gems : [];
          const leadName = (allGems[0] && allGems[0].name) || "";
          const exKey = normGemNameGlobal(leadName);
          if (!exKey) return;
          const exList = guideTargetsByExact.get(exKey);
          if (exList && exList.length) {
            const picked = exList.find(e => !matchedTargetIndices.has(e._targetIdx)) || exList[0];
            matchedTargetIndices.add(picked._targetIdx);
            assignedTargetByGi.set(gi, picked);
          }
        });
        groups.forEach((grp, gi) => {
          if (assignedTargetByGi.has(gi)) return;
          const allGems = Array.isArray(grp.gems) ? grp.gems : [];
          const leadName = (allGems[0] && allGems[0].name) || "";
          const ck = canonicalSkillKey(leadName);
          if (!ck) return;
          const kList = guideTargetsByKey.get(ck);
          if (kList && kList.length) {
            const picked = kList.find(e => !matchedTargetIndices.has(e._targetIdx)) || kList[0];
            matchedTargetIndices.add(picked._targetIdx);
            assignedTargetByGi.set(gi, picked);
          }
        });
        diffMatchedSkills = matchedTargetIndices.size;

        groups.forEach((grp, gi) => {
          const allGems = Array.isArray(grp.gems) ? grp.gems : [];
          const leadName = (allGems[0] && allGems[0].name) || "";
          const sups = allGems.slice(1);
          const activeSups = sups.filter(gm => gm && gm.name && gm.enabled !== false);
          const guideMatch = assignedTargetByGi.get(gi) || null;
          if (!guideMatch) {
            diffOffTargetSkills++;
            if (firstOffTargetGi < 0) firstOffTargetGi = gi;
            if (leadName) offTargetSkillNames.push(leadName);
            rowDiffByGi.set(gi, { status: "off-target", guideMatch: null, missingTargetSups: [], wrongCount: 0, upgradeCount: 0, matchedSupCount: 0, targetSupCount: 0, spectreSwapNote: "" });
            return;
          }
          const targetSups = guideMatch.supports || [];
          const targetSupNames = new Set(targetSups.map(s => normGemNameGlobal(s.name)));
          const targetByFamily = new Map(targetSups.map(s => [gemBaseFamily(s.name), s]));
          const equippedSupNames = new Set(activeSups.map(s => normGemNameGlobal(s.name)));
          const equippedFamilies = new Set(activeSups.map(s => gemBaseFamily(s.name)));
          const missingTargetSups = targetSups.filter(s => !equippedSupNames.has(normGemNameGlobal(s.name)) && !equippedFamilies.has(gemBaseFamily(s.name)));
          let wrongCount = 0;
          let upgradeCount = 0;
          let matchedSupCount = 0;
          for (const gm of activeSups) {
            const gLo = normGemNameGlobal(gm.name);
            const fam = gemBaseFamily(gm.name);
            const famTarget = targetByFamily.get(fam);
            const isExact = targetSupNames.has(gLo) || (famTarget && isSupportSatisfyingTargetGlobal(gm.name, famTarget.name));
            const isUpgrade = !isExact && !!famTarget;
            if (isExact) matchedSupCount++;
            else if (isUpgrade) { upgradeCount++; matchedSupCount++; }
            else wrongCount++;
          }
          const spectreSwapNote = (isSpectreSkillName(leadName) && isSpectreSkillName(guideMatch.name) && normGemNameGlobal(leadName) !== normGemNameGlobal(guideMatch.name))
            ? guideMatch.name.replace(/^Spectre:\s*/i, "")
            : "";
          diffWrongSupsTotal += wrongCount;
          diffMissingSupsTotal += missingTargetSups.length;
          diffUpgradeSupsTotal += upgradeCount;
          const needsWork = wrongCount > 0 || missingTargetSups.length > 0 || upgradeCount > 0 || !!spectreSwapNote;
          if (needsWork) {
            if (firstMismatchGi < 0) firstMismatchGi = gi;
            if (leadName) mismatchSkillNames.push(leadName);
          }
          rowDiffByGi.set(gi, {
            status: needsWork ? "needs-work" : "matched",
            guideMatch,
            targetSups,
            targetSupNames,
            targetByFamily,
            missingTargetSups,
            wrongCount,
            upgradeCount,
            matchedSupCount,
            targetSupCount: targetSups.length,
            spectreSwapNote
          });
        });
      }

      // Live DPS & Real Mana/s sustain
      const clearDpsVal = Number((sheetNow && sheetNow.metrics && sheetNow.metrics.combinedDps) || 0);
      const bossInfo = ctx.getBossDpsInfo(sheetNow);
      const bossDpsVal = bossInfo ? bossInfo.dps : Number((sheetNow && sheetNow.bossDps) || 0);
      const apsVal = Number((sheetNow && sheetNow.metrics && sheetNow.metrics.speed) || 0);
      const manaInfo = ctx.getManaSustainInfo(sheetNow);
      const clearGrpIdxForMana = findPrimaryClearSkillGroupIndex(groups);
      const clearGrpForMana = clearGrpIdxForMana >= 0 ? groups[clearGrpIdxForMana] : groups[0];
      const clearNameForMana = (clearGrpForMana && clearGrpForMana.gems && clearGrpForMana.gems[0] && clearGrpForMana.gems[0].name)
        || (sheetNow && sheetNow.clearSkillName)
        || "Main Skill";
      const clearGems = (clearGrpForMana && Array.isArray(clearGrpForMana.gems)) ? clearGrpForMana.gems : [];
      const hasEleArm = clearGems.some((gm, idx) => idx > 0 && /elemental armament|elemental confluence|primal armament/i.test(gm.name || ""));
      const hasEff1 = clearGems.some((gm, idx) => idx > 0 && /^efficiency\s+i$/i.test((gm.name || "").trim()));
      const hasEff2 = clearGems.some((gm, idx) => idx > 0 && /^efficiency\s+ii$/i.test((gm.name || "").trim()));
      const clarityTarget = findSpiritBuffForClarity(groups);

      const missingGuideSkills = (hasTargetSkills && showGuideTargetsInGPanel)
        ? guideOrderedSkills.filter(g => !matchedTargetIndices.has(g._targetIdx))
        : [];

      const totalSupportChanges = diffWrongSupsTotal + diffMissingSupsTotal + diffUpgradeSupsTotal;
      const targetDiffSummary = (hasTargetSkills && showGuideTargetsInGPanel) ? {
        sourceLabel: targetPlanSourceLabel,
        totalTargetSkills: guideOrderedSkills.length,
        matchedSkills: diffMatchedSkills,
        missingSkills: missingGuideSkills.length,
        offTargetSkills: diffOffTargetSkills,
        supportChanges: totalSupportChanges,
        wrongSups: diffWrongSupsTotal,
        missingSups: diffMissingSupsTotal,
        upgradeSups: diffUpgradeSupsTotal,
        firstMismatchGi,
        firstOffTargetGi,
        mismatchSkillNames,
        offTargetSkillNames
      } : null;

      // Optional Guide Pack Gem & Spirit Notes for the player's current level
      let guideGemNotesHtml = "";
      const packGemAdv = guidePack && guidePack.gemAdvice;
      if (packGemAdv && typeof packGemAdv === "object") {
        const pickRule = (arr) => {
          if (!Array.isArray(arr) || !arr.length) return null;
          return arr.find(r => curLvl <= (Number(r.maxLevel) || 100)) || arr[arr.length - 1];
        };
        const advCards = [
          { title: "Skill Gems", rule: pickRule(packGemAdv.skill) },
          { title: "Spirit Budget", rule: pickRule(packGemAdv.spirit) },
          { title: "Support Priority", rule: pickRule(packGemAdv.support) },
          { title: "Boss & Defense Tip", rule: pickRule(packGemAdv.bossTip) }
        ].filter(x => x.rule && (x.rule.text || x.rule.warning));
        if (advCards.length) {
          guideGemNotesHtml = `
            <details class="poe2-guide-gem-notes">
              <summary>
                <span>Guide Gem &amp; Spirit Notes (Lv ${curLvl}) — ${ctx.escHtml(guidePack.name || "Active Guide")}</span>
                <span class="dim" style="font-size:10.5px;font-weight:500;">Expand</span>
              </summary>
              <div class="poe2-guide-gem-grid">
                ${advCards.map(c => `
                  <div class="poe2-guide-gem-card">
                    <div style="font-weight:700;color:var(--gold-bright);margin-bottom:3px;">${ctx.escHtml(c.title)}</div>
                    ${c.rule.text ? `<div>${ctx.formatSafeGuideText(c.rule.text)}</div>` : ""}
                    ${c.rule.warning ? `<div class="poe2-guide-gem-warn"><b>Watch out:</b> ${ctx.formatSafeGuideText(c.rule.warning)}</div>` : ""}
                  </div>
                `).join("")}
              </div>
            </details>
          `;
        }
      }

      // Universal Target Gem Diff Summary Banner + Unified Multi-Stage Switcher
      let targetDiffBannerHtml = "";
      const skillSetSelHtml = ctx.stageSwitcherMod
        ? ctx.stageSwitcherMod.renderTargetHtml(ctx, { kind: "skillSet", fallbackAny: true, compact: true })
        : "";
      const charSkillSetHtml = ctx.stageSwitcherMod
        ? ctx.stageSwitcherMod.renderCharacterHtml(ctx, { kind: "skillSet", fallbackAny: true, label: "My Stage", compact: true })
        : "";
      const hasSkillSetSwitcher = Boolean(skillSetSelHtml);
      const hasSkillNotes = Boolean(skillsIntel.notes && skillsIntel.notes.trim().length > 0 && skillsIntel.hasIntel);
      const skillNotesBtnHtml = hasSkillNotes
        ? `<button id="skillsBuildNotesBtn" type="button" class="btn btn-sm btn-ghost" style="font-size:10.5px;padding:2px 8px;" title="Read target build notes">Notes</button>`
        : "";

      if (targetDiffSummary) {
        const allSynced = targetDiffSummary.missingSkills === 0 && targetDiffSummary.offTargetSkills === 0 && targetDiffSummary.supportChanges === 0;
        targetDiffBannerHtml = `
          <div class="poe2-target-diff-bar">
            <div class="poe2-target-diff-left">
              <span class="pill pill-pink pill-xs">Target Gems</span>
              <b style="color:#f4efe3;">${ctx.escHtml(targetDiffSummary.sourceLabel)}</b>
              <span class="pill ${targetDiffSummary.matchedSkills === targetDiffSummary.totalTargetSkills ? "pill-green" : "pill-amber"} pill-xs num">${targetDiffSummary.matchedSkills}/${targetDiffSummary.totalTargetSkills} Skills</span>
              ${targetDiffSummary.missingSkills > 0 ? `<button id="jumpMissingSkillsBtn" type="button" class="pill pill-pink pill-xs num" style="cursor:pointer;" title="Scroll to missing target skills to add">${targetDiffSummary.missingSkills} to Add</button>` : ""}
              ${targetDiffSummary.supportChanges > 0 ? `<span class="pill pill-amber pill-xs num" title="${targetDiffSummary.missingSups} missing · ${targetDiffSummary.wrongSups} to swap out · ${targetDiffSummary.upgradeSups} tier upgrades">${targetDiffSummary.supportChanges} Support Change${targetDiffSummary.supportChanges === 1 ? "" : "s"}</span>` : ""}
              ${targetDiffSummary.offTargetSkills > 0 ? `<span class="pill pill-red pill-xs num" title="Equipped skills not used in target build">${targetDiffSummary.offTargetSkills} Off-Target</span>` : ""}
              ${allSynced ? `<span class="pill pill-green pill-xs">${ctx.ico("check")} All Target Links Matched</span>` : ""}
            </div>
            <div class="poe2-target-diff-actions">
              ${charSkillSetHtml}
              ${skillSetSelHtml}
              ${skillNotesBtnHtml}
              ${!allSynced ? `<button id="toggleSkillsOnlyChangesBtn" type="button" class="btn btn-sm ${skillsDiffOnlyChanges ? "btn-brass" : "btn-ghost"}" style="font-size:10.5px;padding:2px 8px;" title="Hide already-matched skills and show only gems that need changing">${skillsDiffOnlyChanges ? "Showing Changes Only" : "Only Changes"}</button>` : ""}
            </div>
          </div>
        `;
      } else if (hasSkillSetSwitcher || hasSkillNotes || charSkillSetHtml) {
        targetDiffBannerHtml = `
          <div class="poe2-target-diff-bar">
            <div class="poe2-target-diff-left">
              ${(hasSkillSetSwitcher || hasSkillNotes) ? `<span class="pill pill-pink pill-xs">Target Gems</span><b style="color:#f4efe3;">${ctx.escHtml(skillsIntel.sourceLabel || "Target Build")}</b>` : `<span class="pill pill-amber pill-xs">My Character</span>`}
            </div>
            <div class="poe2-target-diff-actions">
              ${charSkillSetHtml}
              ${skillSetSelHtml}
              ${skillNotesBtnHtml}
            </div>
          </div>
        `;
      }

      const renderTierBadge = (gemName) => {
        const meta = lookupGemMeta(gemName);
        if (!meta || !meta.tier) return "";
        const isLate = meta.isSupport && meta.tier >= 4 && curLvl < 55;
        return `<span class="poe2-sup-tier ${isLate ? "late" : ""}" title="${isLate ? `Tier ${meta.tier} Uncut Support Gem (drops late Act 4 / Endgame)` : `Uncut Support Gem Tier ${meta.tier}`}">T${meta.tier}</span>`;
      };

      // Real Mana/s Header Strip HTML (ONLY show Elemental Armament swap button when character actually has Elemental Armament equipped!)
      let manaHeaderHtml = "";
      if (manaInfo && (manaInfo.burn > 0 || manaInfo.rec > 0)) {
        const isOom = manaInfo.burn > 0 && manaInfo.net < 0;
        const netSigned = `${manaInfo.net >= 0 ? "+" : ""}${manaInfo.net.toFixed(1)}/s`;
        const swapTargetTier = curLvl >= 45 ? "Efficiency II" : "Efficiency I";
        const swapPctLbl = curLvl >= 45 ? "-40%" : "-30%";
        const showEleSwapBtn = isOom && hasEleArm && !hasEff2;
        const showEffUpgradeBtn = isOom && hasEff1 && !hasEff2 && curLvl >= 45;
        const swapBtnText = showEffUpgradeBtn
          ? `Upgrade Efficiency I → Efficiency II (-40%)`
          : `Swap Ele Armament → ${swapTargetTier} (${swapPctLbl})`;
        const swapBtnTip = showEffUpgradeBtn
          ? `Upgrades Efficiency I to Efficiency II (-40% cost) on ${clearNameForMana}`
          : `Replaces Elemental Armament in-place on ${clearNameForMana} (never pushes an extra socket!)`;
        manaHeaderHtml = `
          <div class="poe2-mana-header-strip ${isOom ? "mana-oom" : "mana-ok"}">
            <div>
              <b style="color:${isOom ? "var(--crimson)" : "var(--sage)"};">${ctx.escHtml(clearNameForMana)} Burn: ${manaInfo.burn.toFixed(1)}/s</b>
              <span class="muted"> vs </span>
              <b>Boss Recovery: ${manaInfo.rec.toFixed(1)}/s</b>
              <span class="dim num"> (Regen ${manaInfo.regen.toFixed(1)} + Leech ${manaInfo.leech.toFixed(1)})</span>
              <span class="pill ${isOom ? "pill-red" : "pill-green"} pill-xs num" style="margin-left:6px;">Net ${netSigned}</span>
            </div>
            <div style="display:flex;gap:6px;flex-wrap:wrap;align-items:center;">
              ${(showEleSwapBtn || showEffUpgradeBtn) ? `<button id="swapEffQuickBtn" type="button" class="btn btn-sm btn-brass" data-tier="${ctx.escHtml(swapTargetTier)}" title="${ctx.escHtml(swapBtnTip)}">${ctx.escHtml(swapBtnText)}</button>` : ""}
              ${isOom && clarityTarget.idx >= 0 && !clarityTarget.hasClarityAnywhere && spiritFree >= 10 ? `<button type="button" class="btn btn-sm pg-mana-quick" data-gi="${clarityTarget.idx}" data-gname="Clarity I" title="Link Clarity I (+10 Spirit) to ${ctx.escHtml(clarityTarget.buffName || "Spirit buff")}">+ Clarity I (+10 Sp)</button>` : ""}
            </div>
          </div>
        `;
      }

      // Inline Str/Dex/Int (have/need) Attribute Requirement Status from pobSheet.metrics
      const pmSk = (sheetNow && sheetNow.metrics) ? sheetNow.metrics : null;
      const attrReqHtml = pmSk ? (() => {
        const sHave = Math.round(Number(pmSk.str || 0)), sNeed = Math.round(Number(pmSk.reqStr || 0));
        const dHave = Math.round(Number(pmSk.dex || 0)), dNeed = Math.round(Number(pmSk.reqDex || 0));
        const iHave = Math.round(Number(pmSk.intel || 0)), iNeed = Math.round(Number(pmSk.reqInt || 0));
        const sBad = sNeed > 0 && sHave < sNeed;
        const dBad = dNeed > 0 && dHave < dNeed;
        const iBad = iNeed > 0 && iHave < iNeed;
        const anyBad = sBad || dBad || iBad;
        return `<div class="poe2-attr-req-strip num ${anyBad ? "has-deficit" : ""}" title="${anyBad ? "Attribute requirement deficit — check gems &amp; gear" : "Attributes vs gem &amp; gear requirements (have/need)"}">
          <span style="color:${sBad ? "var(--crimson-bright);font-weight:700" : "#f0a0a0"};">Str ${sHave}/${sNeed}</span>
          <span class="dim">·</span>
          <span style="color:${dBad ? "var(--crimson-bright);font-weight:700" : "#8ee0b0"};">Dex ${dHave}/${dNeed}</span>
          <span class="dim">·</span>
          <span style="color:${iBad ? "var(--crimson-bright);font-weight:700" : "#93c5fd"};">Int ${iHave}/${iNeed}</span>
        </div>`;
      })() : "";

      // Callout 1: Live Spirit Action Callout (all classes, ARC-aware — concise & actionable!)
      let spiritActionCalloutHtml = "";
      if (spiritTotal > 0 || spiritUsed > 0) {
        let spTone = "";
        let spIcon = ctx.ico("spirit");
        let spTag = "";
        let spMsg = "";
        const missingCoreBuff = (missingGuideSkills || []).find(ms =>
          getBaseSpiritCostForSkillName(ms.name) > 0 && !/virtuous barrier/i.test(ms.name)
        );
        if (spiritOver) {
          spTone = "is-crit";
          spIcon = ctx.ico("warn");
          spTag = `Spirit Overcap · ${spiritUsed}/${spiritTotal} Sp`;
          spMsg = `Over budget by <b>${Math.abs(spiritFree)} Spirit</b> — disable an aura or drop a Spirit-taxing support so PoE 2 does not automatically turn off your buff.`;
        } else if (hasCombatFrenzyOn && !hasChargeRegOn) {
          spTone = "is-warn";
          spIcon = ctx.ico("warn");
          spTag = `Spirit Action · ${spiritUsed}/${spiritTotal} Sp (${spiritFree} free)`;
          if (spiritTotal < 120) {
            spMsg = `<b>Combat Frenzy gives 0% DPS without Charge Regulation</b> (needs 120 Sp; you have ${spiritTotal} Sp). Turn <b>OFF</b> Combat Frenzy and slot <b>Clarity II (+20 Sp)</b> + <b>Cannibalism I (+15 Sp)</b> on Herald of Thunder (<b>95/100 Sp</b>) until you get <b>+${Math.max(1, 120 - spiritTotal)} Spirit</b> on Amulet or Body Armour!`;
          } else {
            spMsg = `<b>Combat Frenzy is ON without Charge Regulation</b> — enable <b>Charge Regulation (30 Sp bare)</b> to convert Frenzy Charges into Skill Speed &amp; Combat Prowess!`;
          }
        } else if (hasCombatFrenzyOn && hasChargeRegOn) {
          spTone = "is-ok";
          spIcon = ctx.ico("check");
          spTag = `120+ Spirit Overdrive Active · ${spiritUsed}/${spiritTotal} Sp (${spiritFree} free)`;
          spMsg = spiritFree === 0
            ? `Combat Frenzy + Charge Regulation paired cleanly at exact <b>${spiritUsed}/${spiritTotal} Sp</b> — keep Charge Regulation &amp; Combat Frenzy bare (0 headroom).`
            : `Combat Frenzy + Charge Regulation paired cleanly with <b>${spiritFree} Spirit</b> headroom.`;
        } else if (spiritFree >= 30 && groups.length > 0) {
          spTone = "is-warn";
          spIcon = ctx.ico("spirit");
          spTag = `Unreserved Spirit · ${spiritUsed}/${spiritTotal} Sp (${spiritFree} free)`;
          if (arcMerc && spiritTotal < 120 && hasHeraldOn && hasWindDancerOn && (!hasClarityOn || !hasCannibalismOn)) {
            spMsg = `You have <b>${spiritFree} free Spirit</b> — slot <b>Clarity II (+20 Sp)</b> + <b>Cannibalism I (+15 Sp)</b> on Herald of Thunder (<b>95/100 Sp</b>) until gear hits <b>120+ Spirit</b> for Overdrive!`;
          } else if (missingCoreBuff) {
            spMsg = `You have <b>${spiritFree} unreserved Spirit</b> — room to enable <b>${ctx.escHtml(missingCoreBuff.name)}</b> (${getBaseSpiritCostForSkillName(missingCoreBuff.name, defaultGemLvl)} Sp).`;
          } else {
            spMsg = `You have <b>${spiritFree} unreserved Spirit</b> — room to activate another persistent buff or utility Spirit support (Clarity / Cannibalism / Vitality / Precision).`;
          }
        } else if (arcMerc && hasHeraldOn && hasWindDancerOn && hasClarityOn && hasCannibalismOn && spiritTotal < 120) {
          spTone = "is-ok";
          spIcon = ctx.ico("check");
          spTag = `100-Sp Sustain Active · ${spiritUsed}/${spiritTotal} Sp (${spiritFree} free)`;
          spMsg = `Herald + Wind Dancer + Clarity II + Cannibalism I running cleanly — add <b>+${Math.max(1, 120 - spiritTotal)} Spirit</b> on Amulet/Body Armour to unlock <b>120-Sp Combat Frenzy + Charge Regulation Overdrive</b>.`;
        }
        if (spMsg) {
          spiritActionCalloutHtml = `
            <div class="poe2-live-callout ${spTone}" role="status">
              <div class="poe2-live-callout-head">
                <span class="poe2-live-callout-ico">${spIcon}</span>
                <span class="poe2-live-callout-tag num">${spTag}</span>
              </div>
              <div class="poe2-live-callout-body">${spMsg}</div>
            </div>
          `;
        }
      }

      // Callout 2: Live Gemling Support Color Tracker (ONLY shown when Ascendancy is Gemling Legionnaire!)
      let gemlingTrackerHtml = "";
      const maxSupCol = Math.max(cntR, cntG, cntB);
      const isTripleTie10 = cntR >= 10 && cntR === cntG && cntG === cntB;
      const isAnyTripleTie = maxSupCol > 0 && cntR === cntG && cntG === cntB;
      if (isGemlingAsc) {
        const sHave = pmSk ? Math.floor(Number(pmSk.str || 0)) : 0;
        const dHave = pmSk ? Math.floor(Number(pmSk.dex || 0)) : 0;
        const iHave = pmSk ? Math.floor(Number(pmSk.intel || 0)) : 0;
        const capR = Math.floor(sHave / 5);
        const capG = Math.floor(dHave / 5);
        const capB = Math.floor(iHave / 5);
        const redStudded = maxSupCol > 0 && cntR === maxSupCol;
        const greenStudded = maxSupCol > 0 && cntG === maxSupCol;
        const blueStudded = maxSupCol > 0 && cntB === maxSupCol;
        const needR = Math.max(0, 10 - cntR);
        const needG = Math.max(0, 10 - cntG);
        const needB = Math.max(0, 10 - cntB);
        const trimR = Math.max(0, cntR - 10);
        const trimG = Math.max(0, cntG - 10);
        const trimB = Math.max(0, cntB - 10);
        const attrGaps = [];
        if (pmSk && capR < 10) attrGaps.push(`+${Math.max(1, 50 - sHave)} Str`);
        if (pmSk && capG < 10) attrGaps.push(`+${Math.max(1, 50 - dHave)} Dex`);
        if (pmSk && capB < 10) attrGaps.push(`+${Math.max(1, 50 - iHave)} Int`);

        let actionText = "";
        if (isTripleTie10) {
          actionText = `<b>${cntR}R = ${cntG}G = ${cntB}B Triple-Tie Locked!</b> All 3 <b>Gem Studded</b> bonuses (Crit Immunity, -40% Move Penalty, -30% Skill Cost) &amp; all 3 <b>Gem Enthusiast</b> bonuses (+5% Life/MS/Mana) are ACTIVE.`;
        } else {
          const adds = [];
          if (needR > 0) adds.push(`<b style="color:#f0a0a0;">+${needR} Red</b>`);
          if (needG > 0) adds.push(`<b style="color:#8ee0b0;">+${needG} Green</b>`);
          if (needB > 0) adds.push(`<b style="color:#93c5fd;">+${needB} Blue</b>`);
          const trims = [];
          if (trimR > 0) trims.push(`drop ${trimR} Red`);
          if (trimG > 0) trims.push(`drop ${trimG} Green`);
          if (trimB > 0) trims.push(`drop ${trimB} Blue`);
          const missingBonuses = [];
          if (!redStudded) missingBonuses.push("Crit Immunity");
          if (!greenStudded) missingBonuses.push("-40% Move Penalty");
          if (!blueStudded) missingBonuses.push("-30% Skill Cost");
          const parts = [];
          if (trims.length) parts.push(`Trim excess (${trims.join(" &amp; ")} off utility skills to hit 10)`);
          if (adds.length) parts.push(`Add ${adds.join(" &amp; ")} (0-Spirit utility slots on Herald / Wind Dancer / Voltaic Mark / Emergency Reload)`);
          const effSwapNote = (hasEff1 || hasEff2) && !blueStudded
            ? ` — then swap <b>Efficiency → Elemental Armament II</b> (+25% MORE DPS)!`
            : "";
          const attrWarnNote = attrGaps.length
            ? ` <span style="color:var(--gold-bright);">(Attr cap needs ${attrGaps.join(", ")} for 10/10/10!)</span>`
            : "";
          actionText = `${parts.join(" and ")} for <b>10R = 10G = 10B</b>${missingBonuses.length ? ` → unlocks <b>${missingBonuses.join(" &amp; ")}</b>` : ""}${effSwapNote}${attrWarnNote}`;
        }

        const capMeta = pmSk
          ? `<span class="poe2-gemling-caps num" title="Attribute Support Capacity: 1 support per 5 Str/Dex/Int">Cap: <b style="color:${capR >= 10 ? "#f0a0a0" : "var(--crimson-bright)"};">${capR}R</b> · <b style="color:${capG >= 10 ? "#8ee0b0" : "var(--crimson-bright)"};">${capG}G</b> · <b style="color:${capB >= 10 ? "#93c5fd" : "var(--crimson-bright)"};">${capB}B</b></span>`
          : "";
        gemlingTrackerHtml = `
          <div class="poe2-live-callout poe2-gemling-callout ${isTripleTie10 ? "is-ok" : "is-gold"}" role="status">
            <div class="poe2-gemling-top">
              <div class="poe2-live-callout-head">
                <span class="poe2-live-callout-ico">${ctx.ico("spark")}</span>
                <span class="poe2-live-callout-tag">Gemling Gem Studded</span>
                <span class="poe2-gemling-counts num">
                  <span style="color:#f0a0a0;"><span class="socket-orb orb-r"></span>${cntR}R</span>
                  <span class="dim">·</span>
                  <span style="color:#8ee0b0;"><span class="socket-orb orb-g"></span>${cntG}G</span>
                  <span class="dim">·</span>
                  <span style="color:#93c5fd;"><span class="socket-orb orb-b"></span>${cntB}B</span>
                </span>
                ${capMeta}
              </div>
              <div class="poe2-gemling-badges">
                <span class="poe2-gs-badge ${redStudded ? "is-active-r" : ""}" title="Red most numerous (or tied): Hits against you have no Critical Damage Bonus">${redStudded ? ctx.ico("check") : ""} Crit Immunity [R]</span>
                <span class="poe2-gs-badge ${greenStudded ? "is-active-g" : ""}" title="Green most numerous (or tied): 40% less Movement Speed Penalty while using Skills">${greenStudded ? ctx.ico("check") : ""} -40% Move Pen [G]</span>
                <span class="poe2-gs-badge ${blueStudded ? "is-active-b" : ""}" title="Blue most numerous (or tied): Skills have 30% less Cost">${blueStudded ? ctx.ico("check") : ""} -30% Cost [B]</span>
              </div>
            </div>
            <div class="poe2-live-callout-body">${actionText}</div>
          </div>
        `;
      }

      const tallyStatusPillHtml = isGemlingAsc
        ? (isTripleTie10
          ? `<span class="pill pill-green pill-xs" style="font-size:9.5px;">${ctx.ico("check")} 10R=10G=10B Triple-Tie</span>`
          : (isAnyTripleTie
            ? `<span class="pill pill-green pill-xs" style="font-size:9.5px;">${ctx.ico("check")} ${cntR}=${cntG}=${cntB} Tied</span>`
            : (cntG >= cntR && cntG >= cntB && cntG > 0
              ? `<span class="pill pill-amber pill-xs" style="font-size:9.5px;">Green Highest · Tie 10/10/10</span>`
              : `<span class="pill pill-amber pill-xs" style="font-size:9.5px;">Balance 10R=10G=10B</span>`)))
        : "";

      // Priority Missing Gems & Slot-Wise Level-Up / Quality / Links Queue (Universal + ARC-aware!)
      const getSkillSlotPriorityRank = (leadName, grpRole, guideMatch) => {
        if (guideMatch && Number.isFinite(Number(guideMatch.rank)) && Number(guideMatch.rank) < 50) {
          return Number(guideMatch.rank);
        }
        if (grpRole === "clear") return 1;
        if (grpRole === "boss") return 2;
        const lo = String(leadName || "").toLowerCase();
        if (/voltaic|mark|curse|exposure|galvanic|contagion|despair|conductivity|flammability|hypothermia|orb of storms|reload/i.test(lo)) return 4;
        if (grpRole === "buff" || getBaseSpiritCostForSkillName(leadName) > 0) return 8;
        return 6;
      };
      const getQualityPriorityInfo = (leadName, grpRole, guideMatch) => {
        const lo = String(leadName || "").toLowerCase();
        if (arcMerc) {
          if (lo.includes("shockburst")) return { prio: 1, tag: "20%Q #1", note: "+2 fragments (+25% MORE boss DPS)" };
          if (lo.includes("voltaic mark")) return { prio: 2, tag: "20%Q #2", note: "+Extra Lightning burst (Trial 4 scales!)" };
          if (lo.includes("galvanic")) return { prio: 3, tag: "20%Q #3", note: "+4 bolts/clip + Trial 4 Adv. Thaumaturgy (+30–39% Shock Mag)" };
          return null;
        }
        if (guideMatch && Number(guideMatch.quality || 0) >= 20) {
          return { prio: grpRole === "clear" ? 1 : (grpRole === "boss" ? 2 : 3), tag: "20%Q Target", note: "Target build runs 20% Quality" };
        }
        if (curLvl >= 50 && (grpRole === "clear" || grpRole === "boss")) {
          return { prio: grpRole === "clear" ? 1 : 2, tag: grpRole === "clear" ? "20%Q #1" : "20%Q #2", note: "Primary DPS skill quality" };
        }
        return null;
      };

      const missingGemActions = [];
      if (hasCombatFrenzyOn && !hasChargeRegOn && spiritTotal < 120) {
        const cfGi = groups.findIndex(g => g && g.enabled !== false && g.gems && g.gems[0] && /combat frenzy/i.test(g.gems[0].name || ""));
        missingGemActions.push({
          prio: 0,
          kind: "spirit-off",
          actionLabel: "Turn OFF",
          pillCls: "pill-red",
          gemName: "Combat Frenzy",
          isSupport: false,
          slotName: "Spirit Buff",
          detail: `Frees 30 Sp (0% DPS without Charge Regulation at ${spiritTotal} Sp)`,
          gi: cfGi
        });
      }
      if (hasTargetSkills && showGuideTargetsInGPanel) {
        // 1. Missing active skills (non-spirit-gated first; 120-Sp gated clearly tagged at end!)
        missingGuideSkills.forEach(ms => {
          const isGated = Number(ms.spiritGated || 0) > spiritTotal;
          const isVirtBarrier = /virtuous barrier/i.test(ms.name || "");
          if (isVirtBarrier && curLvl < 60) return;
          const baseRank = Number(ms.rank || 50);
          missingGemActions.push({
            prio: isGated ? (90 + baseRank) : (baseRank * 10),
            kind: isGated ? "gated-skill" : "missing-skill",
            actionLabel: isGated ? `Needs ${ms.spiritGated}+ Sp` : (isVirtBarrier ? "3rd Trial" : "Cut Skill"),
            pillCls: isGated ? "pill-amber" : "pill-pink",
            gemName: ms.name,
            isSupport: false,
            slotName: ms.role === "clear" ? "Clear Slot" : (ms.role === "boss" ? "Boss Slot" : (ms.role === "buff" ? "Spirit Slot" : "Active Slot")),
            detail: isGated
              ? `Hold until gear hits ${ms.spiritGated}+ Spirit`
              : (isVirtBarrier ? "Granted by 3rd Ascendancy Trial (run bare 0 Sp)" : `Cut Lv ${defaultGemLvl} Uncut Gem${ms.supports && ms.supports.length ? ` (${ms.supports.length} target links)` : ""}`),
            gi: -1,
            msObj: ms
          });
        });

        // 2. Per-equipped-skill tier upgrades, missing supports & off-target swaps ordered by slot priority
        groups.forEach((grp, gi) => {
          const rDiff = rowDiffByGi.get(gi);
          if (!rDiff || !rDiff.guideMatch) return;
          const lead = (grp.gems && grp.gems[0]) || { name: "" };
          const sups = (grp.gems || []).slice(1);
          const slotRank = getSkillSlotPriorityRank(lead.name, grp.role, rDiff.guideMatch);
          const grpSp = computeSkillGroupSpiritSummary(lead, sups);
          const baseBuffSp = grpSp.baseSp;
          const isBuffRow = baseBuffSp > 0;
          const spiritCountMul = grpSp.countN;

          // Tier upgrades (e.g., Cooldown Recovery I -> II; never downgrade II/III -> I!)
          sups.forEach((gm, si) => {
            if (!gm || !gm.name || gm.enabled === false) return;
            const gmi = si + 1;
            const fam = gemBaseFamily(gm.name);
            const famTarget = rDiff.targetByFamily.get(fam);
            const isExact = rDiff.targetSupNames.has(normGemNameGlobal(gm.name)) || (famTarget && isSupportSatisfyingTargetGlobal(gm.name, famTarget.name));
            if (!isExact && famTarget) {
              const tm = lookupGemMeta(famTarget.name);
              missingGemActions.push({
                prio: slotRank * 10 + 1,
                kind: "upgrade-sup",
                actionLabel: "Upgrade Tier",
                pillCls: "pill-amber",
                gemName: famTarget.name,
                oldName: gm.name,
                tier: tm && tm.tier ? tm.tier : 0,
                isSupport: true,
                slotName: lead.name,
                detail: `Replace ${gm.name} → ${famTarget.name}`,
                gi,
                gmi
              });
            }
          });

          // Missing target supports
          (rDiff.missingTargetSups || []).forEach((gt, idx) => {
            const tm = lookupGemMeta(gt.name);
            const rawExtraSp = isBuffRow
              ? getSpiritSupportExtraCost(gt.name, baseBuffSp, grpSp.flatSum, grpSp.multProd)
              : { total: 0 };
            const extraSpTotal = rawExtraSp.total * spiritCountMul;
            const needLinkNum = sups.length + idx + 2; // 2 = active + 1st sup -> 5L/6L
            const jewellerTag = needLinkNum === 5 ? " · Needs 5L (Greater Jeweller's)" : (needLinkNum >= 6 ? " · Needs 6L (Perfect Jeweller's)" : "");
            const colOrb = gemColorOrbClass(gt.name);
            const colLabel = colOrb === "orb-r" ? "Red" : (colOrb === "orb-b" ? "Blue" : (colOrb === "orb-w" ? "White" : "Green"));
            const colorTieHint = isGemlingAsc && !isTripleTie10 && ((colOrb === "orb-r" && cntR < 10) || (colOrb === "orb-b" && cntB < 10))
              ? ` · Builds 10R=10G=10B (${colLabel})`
              : "";
            missingGemActions.push({
              prio: slotRank * 10 + 2 + idx * 0.1,
              kind: "missing-sup",
              actionLabel: extraSpTotal > 0 ? `+${extraSpTotal} Sp` : "Cut & Link",
              pillCls: extraSpTotal > 0 ? "pill-blue" : "pill-gold",
              gemName: gt.name,
              tier: tm && tm.tier ? tm.tier : 0,
              isSupport: true,
              slotName: lead.name,
              detail: `${colLabel}${tm && tm.tier ? ` T${tm.tier}` : ""}${colorTieHint}${jewellerTag}`,
              gi,
              spiritLocked: isBuffRow && extraSpTotal > 0 && extraSpTotal > spiritFree
            });
          });

          // Off-target supports equipped (swap out)
          sups.forEach((gm, si) => {
            if (!gm || !gm.name || gm.enabled === false) return;
            const gmi = si + 1;
            const fam = gemBaseFamily(gm.name);
            const famTarget = rDiff.targetByFamily.get(fam);
            const isExact = rDiff.targetSupNames.has(normGemNameGlobal(gm.name)) || (famTarget && isSupportSatisfyingTargetGlobal(gm.name, famTarget.name));
            const isUpgrade = !isExact && !!famTarget;
            if (!isExact && !isUpgrade) {
              const rawExtraSp = isBuffRow ? getSpiritSupportExtraCost(gm.name, baseBuffSp) : { total: 0 };
              const extraSpTotal = rawExtraSp.total * spiritCountMul;
              missingGemActions.push({
                prio: extraSpTotal > 0 ? 5 : (slotRank * 10 + 6),
                kind: "swap-out",
                actionLabel: extraSpTotal > 0 ? `Drop (+${extraSpTotal}Sp)` : "Swap Out",
                pillCls: "pill-red",
                gemName: gm.name,
                isSupport: true,
                slotName: lead.name,
                detail: extraSpTotal > 0
                  ? `Stealing +${extraSpTotal} Spirit on ${lead.name}`
                  : (isGemlingAsc && gemColorOrbClass(gm) === "orb-g" && cntG > 10
                    ? `Excess Green breaking 10R=10G=10B tie on ${lead.name}`
                    : `Not in ${targetPlanSourceLabel} for ${lead.name}`),
                gi,
                gmi
              });
            }
          });
        });
      }
      missingGemActions.sort((a, b) => a.prio - b.prio);

      // Slot-Wise Level-Up, Links & Quality Priority Queue (Ranked #1 -> #N across equipped active skills)
      const slotUpgradeQueue = [];
      groups.forEach((grp, gi) => {
        const allGems = Array.isArray(grp.gems) ? grp.gems : [];
        const lead = allGems[0];
        if (!lead || !lead.name) return;
        if (isBuiltInGrantedSkill(lead.name)) return;
        const rDiff = rowDiffByGi.get(gi) || null;
        const guideMatch = rDiff ? rDiff.guideMatch : null;
        if (rDiff && rDiff.status === "off-target" && grp.enabled === false) return;
        const slotRank = getSkillSlotPriorityRank(lead.name, grp.role, guideMatch);
        const curGemLvl = Math.max(0, Number(lead.level || 0));
        const curGemQual = Math.max(0, Number(lead.quality || 0));
        const lvlCap = defaultGemLvl;
        const lvlGap = curGemLvl > 0 ? Math.max(0, lvlCap - curGemLvl) : 0;
        const equippedSupsCnt = allGems.slice(1).filter(s => s && s.name).length;
        const targetSupsCnt = guideMatch && Array.isArray(guideMatch.supports) ? guideMatch.supports.length : 0;
        const linkGap = targetSupsCnt > 0 ? Math.max(0, targetSupsCnt - equippedSupsCnt) : 0;
        const qualInfo = getQualityPriorityInfo(lead.name, grp.role, guideMatch);
        const needsQual = !!(qualInfo && curGemQual < 20);
        const isSpiritGatedOff = Boolean(arcMerc && spiritTotal < 120 && /combat frenzy|charge regulation|charge infusion/i.test(lead.name));
        slotUpgradeQueue.push({
          gi,
          rank: isSpiritGatedOff ? (90 + slotRank) : slotRank,
          name: lead.name,
          role: grp.role || "",
          enabled: grp.enabled !== false,
          curGemLvl,
          lvlCap,
          lvlGap,
          curGemQual,
          needsQual,
          qualInfo,
          equippedSupsCnt,
          targetSupsCnt,
          linkGap,
          isSpiritGatedOff
        });
      });
      slotUpgradeQueue.sort((a, b) => a.rank - b.rank || b.lvlGap - a.lvlGap);

      const underLeveledCount = slotUpgradeQueue.filter(s => !s.isSpiritGatedOff && s.lvlGap > 0).length;
      const missingActionableCount = missingGemActions.filter(a => a.kind !== "gated-skill").length;
      const totalLinkGaps = slotUpgradeQueue.filter(s => !s.isSpiritGatedOff && s.linkGap > 0).length;
      const hasQueueContent = missingGemActions.length > 0 || slotUpgradeQueue.length > 0;

      let gemPriorityQueueHtml = "";
      if (hasQueueContent) {
        const visibleMissing = skillsQueueShowAllMissing ? missingGemActions : missingGemActions.slice(0, 8);
        const hiddenMissingCnt = Math.max(0, missingGemActions.length - visibleMissing.length);
        gemPriorityQueueHtml = `
          <details id="skillsPriorityQueueDetails" class="poe2-gem-queue-panel" ${skillsPriorityQueueOpen ? "open" : ""}>
            <summary class="poe2-gem-queue-summary">
              <div class="poe2-gem-queue-title">
                <span class="poe2-live-callout-ico">${ctx.ico("spark")}</span>
                <span>Gem Priority Queue</span>
                ${missingActionableCount > 0 ? `<span class="pill pill-amber pill-xs num">${missingActionableCount} Missing / Swap</span>` : `<span class="pill pill-green pill-xs">${ctx.ico("check")} Links Matched</span>`}
                ${underLeveledCount > 0 ? `<span class="pill pill-pink pill-xs num">${underLeveledCount} Under Lv ${defaultGemLvl}</span>` : `<span class="pill pill-green pill-xs num">Levels Capped (Lv ${defaultGemLvl})</span>`}
                ${totalLinkGaps > 0 ? `<span class="pill pill-blue pill-xs num">${totalLinkGaps} Need Jeweller's</span>` : ""}
              </div>
              <span class="dim" style="font-size:10.5px;">Click any item to jump to slot</span>
            </summary>
            <div class="poe2-gem-queue-grid">
              <div class="poe2-gem-queue-col">
                <div class="poe2-gem-queue-col-hdr">
                  <span>1. Missing &amp; Swap Order (Get In First)</span>
                  <span class="dim num">${missingGemActions.length} item${missingGemActions.length === 1 ? "" : "s"}</span>
                </div>
                ${visibleMissing.length ? `<div class="poe2-gem-queue-list">
                  ${visibleMissing.map((act, idx) => {
                    const iconHtml = act.isSupport
                      ? ctx.renderSupportGemVisual(act.gemName, 18)
                      : ctx.resolveSkillMedallionVisual(act.gemName, 20, "default");
                    const quickBtn = act.kind === "missing-sup" && !act.spiritLocked && act.gi >= 0
                      ? `<button type="button" class="btn btn-sm btn-ghost pg-q-add-sup" data-gi="${act.gi}" data-gname="${ctx.escHtml(act.gemName)}" title="Slot ${ctx.escHtml(act.gemName)} into ${ctx.escHtml(act.slotName)} in PoB2 sim">+ Sim</button>`
                      : (act.kind === "upgrade-sup" && act.gi >= 0
                        ? `<button type="button" class="btn btn-sm btn-ghost pg-q-upg-sup" data-gi="${act.gi}" data-gmi="${act.gmi}" data-gname="${ctx.escHtml(act.gemName)}" title="Upgrade to ${ctx.escHtml(act.gemName)} in PoB2 sim">↑ Sim</button>`
                        : (act.kind === "spirit-off" && act.gi >= 0
                          ? `<button type="button" class="btn btn-sm btn-ghost pg-q-toggle-off" data-gi="${act.gi}" title="Disable ${ctx.escHtml(act.gemName)} in PoB2 sim">Off</button>`
                          : ""));
                    return `<div class="poe2-gem-q-row ${act.kind === "gated-skill" ? "is-gated" : ""}" data-q-gi="${act.gi}" data-q-kind="${ctx.escHtml(act.kind)}" role="button" tabindex="0">
                      <span class="poe2-gem-q-rank num">#${idx + 1}</span>
                      <span class="poe2-gem-q-ico">${iconHtml}</span>
                      <div class="poe2-gem-q-info">
                        <div class="poe2-gem-q-name">
                          <b>${ctx.escHtml(act.gemName)}</b>
                          <span class="dim">→ ${ctx.escHtml(act.slotName)}</span>
                        </div>
                        <div class="poe2-gem-q-sub">${ctx.escHtml(act.detail)}</div>
                      </div>
                      <span class="pill ${ctx.escHtml(act.pillCls)} pill-xs">${ctx.escHtml(act.actionLabel)}</span>
                      ${quickBtn}
                    </div>`;
                  }).join("")}
                </div>
                ${(hiddenMissingCnt > 0 || skillsQueueShowAllMissing && missingGemActions.length > 8) ? `<button id="skillsQueueToggleMoreBtn" type="button" class="btn btn-sm btn-ghost" style="margin-top:6px;width:100%;justify-content:center;font-size:10.5px;">${skillsQueueShowAllMissing ? "Show Top 8 Only" : `Show All ${missingGemActions.length} Missing / Swap Gems (+${hiddenMissingCnt} more)`}</button>` : ""}`
                : `<div class="dim" style="font-size:11.5px;padding:8px 4px;">All target skills and supports are matched!</div>`}
              </div>

              <div class="poe2-gem-queue-col">
                <div class="poe2-gem-queue-col-hdr">
                  <span>2. Level-Up, Links &amp; Quality Order (By Slot)</span>
                  <span class="dim num">Char Lv ${curLvl} → Max Gem Lv ${defaultGemLvl}</span>
                </div>
                ${slotUpgradeQueue.length ? `<div class="poe2-gem-queue-list">
                  ${slotUpgradeQueue.map((sq, idx) => {
                    const roleTag = sq.role === "clear" ? "Clear" : (sq.role === "boss" ? "Boss" : (sq.role === "buff" ? "Spirit" : "Utility"));
                    const lvlPill = sq.isSpiritGatedOff
                      ? `<span class="pill pill-amber pill-xs">Hold (120+ Sp)</span>`
                      : (sq.lvlGap > 0
                        ? `<button type="button" class="poe2-gem-gap-pill is-lvl pg-quick-lvl" data-gi="${sq.gi}" data-target-lvl="${sq.lvlCap}" title="Cut Lv ${sq.lvlCap} Uncut Gem (currently Lv ${sq.curGemLvl}, -${sq.lvlGap} behind cap) — Click to preview Lv ${sq.lvlCap} in PoB2">Lv ${sq.curGemLvl}→${sq.lvlCap}</button>`
                        : `<span class="pill pill-green pill-xs num">Lv ${sq.curGemLvl}</span>`);
                    const linkNeedNum = sq.targetSupsCnt + 1;
                    const jewellerName = linkNeedNum >= 6 ? "Perfect Jeweller's (6L)" : (linkNeedNum === 5 ? "Greater Jeweller's (5L)" : "Lesser Jeweller's (4L)");
                    const linkPill = !sq.isSpiritGatedOff && sq.linkGap > 0
                      ? `<span class="pill pill-blue pill-xs num" title="Equipped ${sq.equippedSupsCnt}/${sq.targetSupsCnt} supports — needs ${jewellerName}">${sq.equippedSupsCnt}/${sq.targetSupsCnt}L</span>`
                      : "";
                    const qualPill = !sq.isSpiritGatedOff && sq.needsQual && sq.qualInfo
                      ? `<button type="button" class="poe2-gem-gap-pill is-qual pg-quick-qual" data-gi="${sq.gi}" data-target-qual="20" title="${ctx.escHtml(sq.qualInfo.note)} — Click to preview 20%Q in PoB2">${ctx.escHtml(sq.qualInfo.tag)}</button>`
                      : (sq.curGemQual >= 20 ? `<span class="pill pill-green pill-xs num">20%Q</span>` : "");
                    const subParts = [];
                    if (sq.isSpiritGatedOff) subParts.push("Turn OFF until 120+ Spirit");
                    else {
                      if (sq.lvlGap > 0) subParts.push(`Cut Lv ${sq.lvlCap} Uncut Gem (+${sq.lvlGap} lvl${sq.lvlGap === 1 ? "" : "s"})`);
                      if (sq.linkGap > 0) subParts.push(`Open ${sq.targetSupsCnt} links (${jewellerName})`);
                      if (sq.needsQual && sq.qualInfo) subParts.push(sq.qualInfo.note);
                      if (!subParts.length) subParts.push("Up to date for your level");
                    }
                    return `<div class="poe2-gem-q-row ${sq.isSpiritGatedOff ? "is-gated" : ""}" data-q-gi="${sq.gi}" data-q-kind="slot" role="button" tabindex="0">
                      <span class="poe2-gem-q-rank num">#${idx + 1}</span>
                      <span class="poe2-gem-q-ico">${ctx.resolveSkillMedallionVisual(sq.name, 20, sq.role || "default")}</span>
                      <div class="poe2-gem-q-info">
                        <div class="poe2-gem-q-name">
                          <b>${ctx.escHtml(sq.name)}</b>
                          <span class="dim">${ctx.escHtml(roleTag)}</span>
                        </div>
                        <div class="poe2-gem-q-sub">${ctx.escHtml(subParts.join(" · "))}</div>
                      </div>
                      <div class="poe2-gem-q-pills">${lvlPill}${linkPill}${qualPill}</div>
                    </div>`;
                  }).join("")}
                </div>`
                : `<div class="dim" style="font-size:11.5px;padding:8px 4px;">No active skills detected yet.</div>`}
              </div>
            </div>
          </details>
        `;
      }

      body.innerHTML = `
        <div class="poe2-g-topbar">
          <div class="poe2-spirit-meter" title="${ctx.escHtml(spInfo.warning || "Live strict Spirit reservation from embedded Path of Building 2")}">
            <span class="poe2-spirit-orb">S</span>
            <div>
              <div style="font-weight:700;color:${spiritOver ? "var(--crimson)" : (spInfo.zeroHeadroom ? "var(--gold-bright)" : "var(--gold-bright)")};line-height:1.1;">
                Spirit: ${spiritUsed} / ${spiritTotal}
                <span class="muted" style="font-weight:500;">(${spiritOver ? `${spiritFree} OVERCAP!` : `${spiritFree} free`})</span>
                ${spInfo.zeroHeadroom ? `<span class="pill pill-amber pill-xs" style="margin-left:4px;font-size:9.5px;">0 headroom — don't add mult supports!</span>` : ""}
                ${spiritOver ? `<span class="pill pill-red pill-xs" style="margin-left:4px;font-size:9.5px;">Buff Disabled!</span>` : ""}
              </div>
              <div class="poe2-spirit-bar" style="margin-top:3px;"><div class="poe2-spirit-fill ${spiritOver ? "over" : ""}" style="transform:scaleX(${(spiritPct / 100).toFixed(4)});"></div></div>
            </div>
          </div>
          ${attrReqHtml}
          <div class="poe2-color-tally" title="${isGemlingAsc ? "Equipped active support colors — Gemling 'Gem Studded' activates each color tied for highest (10R = 10G = 10B activates ALL THREE!)" : "Equipped active support gem color tally"}">
            <span class="dim" style="font-size:10px;text-transform:uppercase;letter-spacing:.04em;">Supports:</span>
            <span class="ct-item" style="color:var(--crimson);"><span class="socket-orb orb-r"></span>${cntR}</span>
            <span class="ct-item" style="color:var(--sage);"><span class="socket-orb orb-g"></span>${cntG}</span>
            <span class="ct-item" style="color:var(--cyan);"><span class="socket-orb orb-b"></span>${cntB}</span>
            ${tallyStatusPillHtml}
          </div>
          ${hasTargetSkills ? `<label class="pob-cfg-inline" style="font-size:11px;cursor:pointer;" title="Overlay target build skills, off-target swaps, tier upgrades, and missing ghost sockets right on each row">
            <input type="checkbox" id="toggleGuideTargetsG" ${showGuideTargetsInGPanel ? "checked" : ""} /> Show Target Diff
          </label>` : ""}
        </div>

        ${targetDiffBannerHtml}
        ${spiritActionCalloutHtml}
        ${gemlingTrackerHtml}
        ${gemPriorityQueueHtml}
        ${guideGemNotesHtml}
        ${manaHeaderHtml}

        <div class="gem-picker-bar">
          <div class="gem-picker-wrap">
            <input id="addSkillPickerInput" type="text" class="gem-picker-input" autocomplete="off" spellcheck="false"
              placeholder="+ Cut / Add Skill or Spirit Gem (${activeCatalogCnt || "all"} PoE 2 1.0 gems)…" aria-label="Search and add Skill or Spirit Gem" />
            <div id="addSkillPickerMenu" class="gem-picker-menu" style="display:none;" role="listbox"></div>
          </div>
        </div>

        ${pobSkillsFreshScan ? `<div class="subbox" style="margin-bottom:10px;border-color:var(--sage);background:var(--sage-bg);color:var(--sage-bright);font-size:12px;">
          <b>Clean Slate Ready:</b> Search &amp; pick your real <b>Skill / Spirit Gems</b> above (or press <b>Ctrl+C</b> on Skill Gems in PoE 2's <b>G</b> panel while <b>F6</b> is ON), then click any ghost socket or <b>+ Add Support…</b> to link supports!
        </div>` : ""}

        <div class="poe2-g-rows">
          ${(() => {
            if (!groups.length) {
              return `<div class="subbox muted" style="text-align:center;font-size:12px;padding:16px 14px;display:flex;flex-direction:column;align-items:center;gap:10px;">
                <div>0 real skills added yet — search &amp; pick a Skill Gem above, press <b>Ctrl+C</b> on a Skill Gem in PoE 2, or load a build:</div>
                <div style="display:flex;gap:8px;flex-wrap:wrap;justify-content:center;">
                  <button id="skillsEmptyImportBtn" type="button" class="btn btn-sm btn-brass">Import Build</button>
                  <button id="skillsEmptyStartersBtn" type="button" class="btn btn-sm btn-gold-cta">Browse 10-Class Starters</button>
                </div>
              </div>`;
            }
            const rowHtmlArr = groups.map((grp, gi) => {
              const allGems = Array.isArray(grp.gems) ? grp.gems : [];
              const lead = allGems[0] || { name: "", level: defaultGemLvl, quality: 0, enabled: true };
              const sups = allGems.slice(1);
              const leadOrb = gemColorOrbClass(lead);
              const accentCls = leadOrb === "orb-r" ? "accent-r" : (leadOrb === "orb-b" ? "accent-b" : "accent-g");
              const leadMeta = lookupGemMeta(lead.name);
              const isMinionActive = isActiveMinionSkillNameGlobal(lead.name, leadMeta);
              const isCountableSkill = isCountableSkillNameGlobal(lead.name, lead, leadMeta);
              const effLeadSp = getEffectiveBaseSpiritCost(lead);
              const isSpiritSkill = !!(leadMeta && leadMeta.isSpirit) || effLeadSp > 0;
              const isPersistentBuff = isSpiritSkill && !isMinionActive;
              if (skillsViewFilter === "active" && isPersistentBuff) return "";
              if (skillsViewFilter === "buffs" && !isSpiritSkill) return "";
              if (skillsSearchQuery) {
                const sq = skillsSearchQuery.toLowerCase();
                const matchLead = (lead.name || "").toLowerCase().includes(sq);
                const matchSup = sups.some(s => (s.name || "").toLowerCase().includes(sq));
                if (!matchLead && !matchSup) return "";
              }
              const baseBuffSp = isSpiritSkill ? effLeadSp : 0;
              const rowDiff = rowDiffByGi.get(gi) || null;
              const guideMatch = rowDiff ? rowDiff.guideMatch : null;
              const isOffTargetSkill = !!(rowDiff && rowDiff.status === "off-target");
              const isRowNeedsWork = !!(rowDiff && rowDiff.status === "needs-work");
              const isRowMatchedExact = !!(rowDiff && rowDiff.status === "matched");
              if (skillsDiffOnlyChanges && hasTargetSkills && showGuideTargetsInGPanel && isRowMatchedExact) {
                return "";
              }
              const targetSups = (rowDiff && rowDiff.targetSups) || [];
              const targetSupNames = (rowDiff && rowDiff.targetSupNames) || new Set();
              const targetByFamily = (rowDiff && rowDiff.targetByFamily) || new Map();
              const missingTargetSups = (rowDiff && rowDiff.missingTargetSups) || [];
              const wsNum = Number(grp.weaponSet || 0);
              const statChip = grp.role === "clear" && clearDpsVal > 0
                ? `<span class="pill pill-green pill-xs num">${Math.round(clearDpsVal).toLocaleString()} DPS · ${apsVal.toFixed(1)} APS</span>`
                : (grp.role === "boss" && bossDpsVal > 0
                  ? `<span class="pill pill-red pill-xs num" title="${ctx.escHtml((bossInfo && bossInfo.tip) || "")}">${Math.round(bossDpsVal).toLocaleString()} Boss${bossInfo && bossInfo.sub ? ` (${ctx.escHtml(bossInfo.sub)})` : ""}</span>`
                  : (isPersistentBuff
                    ? `<span class="pill pill-blue pill-xs">${grp.enabled !== false ? `Spirit ON (${baseBuffSp})` : "Spirit OFF"}</span>`
                    : ""));
              const emblemInner = ctx.resolveSkillMedallionVisual(lead.name, 34, grp.role || "default");

              const slotsHtml = [];
              sups.forEach((gm, si) => {
                const gmi = si + 1;
                const isSupDisabled = gm.enabled === false;
                const fam = gemBaseFamily(gm.name);
                const famTarget = targetByFamily.get(fam);
                const isExactTarget = !isSupDisabled && !!guideMatch && (targetSupNames.has(normGemNameGlobal(gm.name)) || (famTarget && isSupportSatisfyingTargetGlobal(gm.name, famTarget.name)));
                const isFamilyUpgrade = !isSupDisabled && !!guideMatch && !isExactTarget && !!famTarget;
                const isTargetHit = isExactTarget || isFamilyUpgrade;
                const isOffTargetSup = !isSupDisabled && !!guideMatch && !isTargetHit;
                if (slotsHtml.length > 0) slotsHtml.push(`<span class="poe2-link-bar"></span>`);
                const supTitle = isSupDisabled
                  ? "Support disabled"
                  : (isExactTarget
                    ? "Matches Target Build"
                    : (isFamilyUpgrade
                      ? `Lower-tier version equipped · Upgrade to ${famTarget.name} once it drops`
                      : (isOffTargetSup
                        ? "Not in Target Build — swap this out"
                        : "Equipped support")));
                slotsHtml.push(`<span class="poe2-sup-slot filled pg-sup-toggle ${isTargetHit ? "matched" : (isOffTargetSup ? "off-target" : "")} ${isSupDisabled ? "is-off" : ""}" data-gi="${gi}" data-gmi="${gmi}" role="button" tabindex="0" title="${ctx.escHtml(supTitle)} · Click to ${isSupDisabled ? "enable" : "disable"} · Click × to unsocket">
                  ${ctx.renderSupportGemVisual(gm.name, 18)}
                  <span class="poe2-sup-name">${ctx.escHtml(gm.name)}</span>
                  ${renderTierBadge(gm.name)}
                  ${isExactTarget ? `<span class="poe2-sup-check" title="Matches target build">${ctx.ico("check")}</span>` : ""}
                  ${isFamilyUpgrade ? `<button type="button" class="poe2-sup-tier late pg-upgrade-sup" data-gi="${gi}" data-gmi="${gmi}" data-gname="${ctx.escHtml(famTarget.name)}" style="cursor:pointer;" title="Replace ${ctx.escHtml(gm.name)} with ${ctx.escHtml(famTarget.name)} once you cut it in-game">↑ ${ctx.escHtml(famTarget.name)}</button>` : ""}
                  ${isOffTargetSup ? `<span class="poe2-sup-swap-tag" title="Not in target build — drop or replace">Swap Out</span>` : ""}
                  <button type="button" class="gem-sup-rm pg-del" data-gi="${gi}" data-gmi="${gmi}" aria-label="Remove ${ctx.escHtml(gm.name)}">×</button>
                </span>`);
              });
              // Always show ALL missing target supports (never hide them behind wrong equipped supports!)
              const ghostsToShow = missingTargetSups;
              if (ghostsToShow.length > 0 && rowDiff && rowDiff.wrongCount > 0) {
                slotsHtml.push(`<span class="poe2-swap-divider" title="Target supports to slot into ${ctx.escHtml(lead.name)}">Swap In</span>`);
              }
              const rowSpSummary = isSpiritSkill ? computeSkillGroupSpiritSummary(lead, sups) : null;
              const ghostCountMul = rowSpSummary ? rowSpSummary.countN : 1;
              const curGhostFlat = rowSpSummary ? rowSpSummary.flatSum : 0;
              const curGhostMult = rowSpSummary ? rowSpSummary.multProd : 1.0;
              ghostsToShow.forEach((gt, gti) => {
                if (slotsHtml.length > 0 && !(gti === 0 && rowDiff && rowDiff.wrongCount > 0)) {
                  slotsHtml.push(`<span class="poe2-link-bar dimmed"></span>`);
                }
                const rawExtraSp = isSpiritSkill
                  ? getSpiritSupportExtraCost(gt.name, baseBuffSp, curGhostFlat, curGhostMult)
                  : { total: 0 };
                const extraSpTotal = rawExtraSp.total * ghostCountMul;
                const spiritLocked = isSpiritSkill && extraSpTotal > 0 && extraSpTotal > spiritFree;
                if (spiritLocked) {
                  slotsHtml.push(`<button type="button" class="poe2-sup-slot ghost spirit-locked" disabled title="Needs +${extraSpTotal} Spirit headroom — socketing at ${spiritFree} headroom exceeds available Spirit!">
                    ${ctx.renderSupportGemVisual(gt.name, 18, "opacity:.45;")}
                    <span class="poe2-sup-name">${ctx.escHtml(gt.name)}</span>
                    <span class="spirit-lock-tag">${ctx.ico("lockSm")} +${extraSpTotal} Sp</span>
                  </button>`);
                } else {
                  slotsHtml.push(`<button type="button" class="poe2-sup-slot ghost pg-add-ghost" data-gi="${gi}" data-gname="${ctx.escHtml(gt.name)}" title="Target link: ${ctx.escHtml(gt.note || gt.name)}${extraSpTotal > 0 ? ` (+${extraSpTotal} Spirit)` : ""} — Click to slot into ${ctx.escHtml(lead.name)}">
                    ${ctx.renderSupportGemVisual(gt.name, 18, "opacity:.75;")}
                    <span class="poe2-sup-name">+ ${ctx.escHtml(gt.name)}</span>
                    ${extraSpTotal > 0 ? `<span class="poe2-sup-tier" title="Reserves +${extraSpTotal} Spirit">+${extraSpTotal}Sp</span>` : renderTierBadge(gt.name)}
                  </button>`);
                }
              });
              const emptyCount = Math.max(0, 5 - sups.length - ghostsToShow.length);
              for (let ei = 0; ei < emptyCount; ei++) {
                if (slotsHtml.length > 0) slotsHtml.push(`<span class="poe2-link-bar dimmed"></span>`);
                slotsHtml.push(`<span class="poe2-sup-slot empty" title="Open support socket — use the + Support search box">○</span>`);
              }

              const rowTargetPill = isOffTargetSkill
                ? `<span class="pill pill-red pill-xs" title="Not in ${ctx.escHtml(targetPlanSourceLabel)} — safe to drop once swapped">Drop / Off-Target</span>`
                : (isRowMatchedExact
                  ? `<span class="pill pill-green pill-xs" title="All target links matched">${ctx.ico("check")} Target</span>`
                  : (isRowNeedsWork && rowDiff
                    ? `<span class="pill pill-amber pill-xs num" title="Target links matched vs required">${rowDiff.matchedSupCount}/${rowDiff.targetSupCount} Target${rowDiff.wrongCount ? ` · ${rowDiff.wrongCount} drop` : ""}</span>`
                    : ""));
              const spectreBadge = (rowDiff && rowDiff.spectreSwapNote)
                ? `<span class="pill pill-pink pill-xs" title="Target build binds Spectre: ${ctx.escHtml(rowDiff.spectreSwapNote)}">Bind: ${ctx.escHtml(rowDiff.spectreSwapNote)}</span>`
                : "";
              const syncRowBtn = (isRowNeedsWork && guideMatch && targetSups.length > 0)
                ? `<button type="button" class="btn btn-sm btn-ghost pg-sync-row-target" data-gi="${gi}" data-tname="${ctx.escHtml(guideMatch.name)}" style="font-size:10px;padding:2px 7px;color:#ecc4d7;border-color:rgba(212,106,156,0.30);" title="Replace this row's supports in PoB2 sim with all ${targetSups.length} target links">Sync Links</button>`
                : "";

              return `
              <div class="poe2-skill-row ${accentCls} ${isOffTargetSkill ? "is-off-target" : (isRowMatchedExact ? "is-target-matched" : "")} ${grp.enabled === false ? "is-disabled" : ""}" data-skill-gi="${gi}" style="${pobSkillsLastGroup === gi ? "border-color:var(--sage);" : ""}">
                <div class="poe2-skill-left">
                  <input type="checkbox" class="psg-en" data-gi="${gi}" ${grp.enabled !== false ? "checked" : ""} title="Enable / toggle this skill" />
                  <div class="poe2-gem-medallion ${leadOrb}" title="${ctx.escHtml(lead.name)} (${ctx.escHtml((leadMeta && leadMeta.tags) || "Skill Gem")})">
                    ${emblemInner}
                    <span class="poe2-gem-lvl-badge">L${Number(lead.level || 0) || "?"}</span>
                  </div>
                  <div class="poe2-skill-meta">
                    <div class="poe2-skill-title-row">
                      <span class="poe2-skill-title" title="${ctx.escHtml(lead.name)}">${ctx.escHtml(lead.name || "Unnamed Skill")}</span>
                      ${guideMatch && guideMatch.keyHint ? `<span class="keycap" style="font-size:9px;padding:0 4px;">${ctx.escHtml(guideMatch.keyHint)}</span>` : ""}
                      ${rowTargetPill}
                      ${spectreBadge}
                    </div>
                    <div class="poe2-skill-sub">
                      <span>Lv <input type="number" min="0" max="40" class="poe2-mini-num pg-lvl" data-gi="${gi}" data-gmi="0" value="${Number(lead.level || 0)}" title="Gem level" /></span>
                      ${(!isBuiltInGrantedSkill(lead.name) && Number(lead.level || 0) > 0 && Number(lead.level || 0) < defaultGemLvl) ? `<button type="button" class="poe2-gem-gap-pill is-lvl pg-quick-lvl" data-gi="${gi}" data-target-lvl="${defaultGemLvl}" title="Char Lv ${curLvl} can equip Lv ${defaultGemLvl} gems (currently Lv ${Number(lead.level || 0)}) — Click to preview Lv ${defaultGemLvl} in PoB2">↑ Lv ${defaultGemLvl}</button>` : ""}
                      <span>Q <input type="number" min="0" max="30" class="poe2-mini-num pg-qual" data-gi="${gi}" data-gmi="0" value="${Number(lead.quality || 0)}" title="Gem quality %" />%</span>
                      ${(() => {
                        const qi = !isBuiltInGrantedSkill(lead.name) ? getQualityPriorityInfo(lead.name, grp.role, guideMatch) : null;
                        return (qi && Number(lead.quality || 0) < 20)
                          ? `<button type="button" class="poe2-gem-gap-pill is-qual pg-quick-qual" data-gi="${gi}" data-target-qual="20" title="${ctx.escHtml(qi.note)} — Click to preview 20%Q in PoB2">${ctx.escHtml(qi.tag)}</button>`
                          : "";
                      })()}
                      ${(isCountableSkill || Number(lead.count || 1) > 1 || (guideMatch && Number(guideMatch.count || 1) > 1)) ? `<span title="Active minion / totem / instance count in PoB2 DPS &amp; Spirit">×<input type="number" min="1" max="30" class="poe2-mini-num pg-cnt" data-gi="${gi}" data-gmi="0" value="${Math.max(1, Number(lead.count || 1))}" aria-label="Skill instance count" /></span>` : ""}
                      ${(guideMatch && Number(guideMatch.count || 1) > 1 && Math.max(1, Number(lead.count || 1)) !== Number(guideMatch.count)) ? `<span class="pill pill-amber pill-xs num" title="Target build uses ×${guideMatch.count} active instances">Target ×${guideMatch.count}</span>` : ""}
                      <span class="poe2-ws-group" title="Weapon Set binding (I / II / Both)">
                        <button type="button" class="poe2-ws-btn psg-ws-pill ${wsNum === 1 ? "active" : ""}" data-gi="${gi}" data-ws="1">I</button>
                        <button type="button" class="poe2-ws-btn psg-ws-pill ${wsNum === 2 ? "active" : ""}" data-gi="${gi}" data-ws="2">II</button>
                        <button type="button" class="poe2-ws-btn psg-ws-pill ${wsNum === 0 ? "active" : ""}" data-gi="${gi}" data-ws="0">I+II</button>
                      </span>
                    </div>
                    <div class="poe2-skill-sub">
                      <select class="pob-cfg-select psg-role" data-gi="${gi}" title="Skill role" style="font-size:10px;padding:1px 4px;">
                        <option value="clear" ${grp.role === "clear" ? "selected" : ""}>Clear (Main)</option>
                        <option value="boss" ${grp.role === "boss" ? "selected" : ""}>Boss</option>
                        <option value="buff" ${grp.role === "buff" ? "selected" : ""}>Spirit Buff</option>
                        <option value="" ${!["clear", "boss", "buff"].includes(grp.role) ? "selected" : ""}>Utility</option>
                      </select>
                      ${!isPersistentBuff ? `<label class="poe2-fulldps-lbl ${grp.includeInFullDPS ? "is-on" : ""}" title="Include this skill in PoB2 Full DPS calculation"><input type="checkbox" class="psg-fulldps" data-gi="${gi}" ${grp.includeInFullDPS ? "checked" : ""} />Full DPS</label>` : ""}
                      ${statChip}
                    </div>
                  </div>
                </div>
                <div class="poe2-socket-strip">
                  ${slotsHtml.join("")}
                  ${allGems.length < 10 ? `<div class="gem-picker-wrap compact" style="margin-left:8px;flex:0 1 165px;min-width:135px;">
                    <input type="text" class="gem-picker-input add-sup-picker-input" data-gi="${gi}" autocomplete="off" spellcheck="false"
                      placeholder="+ Support (${supportCatalogCnt || "search"})…" aria-label="Search and add support gem for ${ctx.escHtml(lead.name)}" />
                    <div class="gem-picker-menu add-sup-picker-menu" data-gi="${gi}" style="display:none;" role="listbox"></div>
                  </div>` : ""}
                  <div class="poe2-row-actions">
                    ${syncRowBtn}
                    <button type="button" class="btn btn-sm btn-ghost psg-del-grp" data-gi="${gi}" title="Remove entire skill row" aria-label="Remove skill group">×</button>
                  </div>
                </div>
              </div>`;
            }).filter(Boolean);
            if (!rowHtmlArr.length) {
              return `<div class="subbox muted" style="text-align:center;font-size:12px;display:flex;align-items:center;justify-content:center;gap:10px;flex-wrap:wrap;">
                <span>${skillsDiffOnlyChanges && !skillsSearchQuery && skillsViewFilter === "all" ? "All equipped skills match the target build!" : `No skills match the current filter${skillsSearchQuery ? ` ("${ctx.escHtml(skillsSearchQuery)}")` : ""}.`}</span>
                <button id="skillsResetFilterBtn" type="button" class="btn btn-sm btn-ghost">Show All Skills</button>
              </div>`;
            }
            return rowHtmlArr.join("");
          })()}

          ${missingGuideSkills.length ? `
            <div id="missingTargetSkillsSection" class="poe2-missing-skills-hdr">
              <span>Missing Target Skills (${missingGuideSkills.length} to Cut / Add for ${ctx.escHtml(targetPlanSourceLabel)})</span>
              <span style="font-weight:500;text-transform:none;letter-spacing:0;color:var(--text-2);font-size:10.5px;">Click "+ Add w/ Links" to preview in PoB2 sim</span>
            </div>
          ` : ""}

          ${missingGuideSkills.map(ms => {
            const msEmb = ctx.resolveSkillMedallionVisual(ms.name, 34, ms.role || "default");
            const supListStr = (ms.supports || []).map(s => s.name).join("||");
            return `
            <div class="poe2-skill-row is-ghost">
              <div class="poe2-skill-left">
                <div class="poe2-gem-medallion ${gemColorOrbClass(ms.name)}" style="opacity:.86;">
                  ${msEmb}
                </div>
                <div class="poe2-skill-meta">
                  <div class="poe2-skill-title-row">
                    <span class="poe2-skill-title" style="color:#ecc4d7;">${ctx.escHtml(ms.name)}</span>
                    ${Number(ms.count || 1) > 1 ? `<span class="pill pill-amber pill-xs num" title="Target active count">×${Number(ms.count)}</span>` : ""}
                    ${Number(ms.spiritGated || 0) > spiritTotal ? `<span class="pill pill-amber pill-xs" title="Hold until gear reaches ${Number(ms.spiritGated)}+ Spirit">Needs ${Number(ms.spiritGated)}+ Sp</span>` : `<span class="pill pill-pink pill-xs">Add Skill</span>`}
                    ${ms.keyHint ? `<span class="keycap" style="font-size:9px;padding:0 4px;">${ctx.escHtml(ms.keyHint)}</span>` : ""}
                  </div>
                  <div class="poe2-skill-sub">
                    <span>${ms.label ? `${ctx.escHtml(ms.label)} · ` : ""}${ms.supports.length ? `${ms.supports.length} target link${ms.supports.length === 1 ? "" : "s"}` : "Target build skill"}${ms.quality >= 20 ? " · 20%Q priority" : ""} · Not in your equipped gems yet</span>
                  </div>
                </div>
              </div>
              <div class="poe2-socket-strip">
                ${ms.supports.slice(0, 6).map((sp, i) => `
                  ${i > 0 ? `<span class="poe2-link-bar dimmed"></span>` : ""}
                  <span class="poe2-sup-slot ghost" style="pointer-events:none;opacity:.88;">
                    ${ctx.renderSupportGemVisual(sp.name, 18)}
                    <span class="poe2-sup-name">${ctx.escHtml(sp.name)}</span>
                    ${renderTierBadge(sp.name)}
                  </span>
                `).join("")}
                <div class="poe2-row-actions" style="margin-left:auto;">
                  ${ms.supports.length ? `<button type="button" class="btn btn-sm btn-brass pg-add-guide-skill" data-sname="${ctx.escHtml(ms.name)}" data-srole="${ctx.escHtml(ms.role)}" data-sws="${Number(ms.weaponSet || 0)}" data-scount="${Math.max(1, Number(ms.count || 1))}" data-sminion="${ctx.escHtml(ms.skillMinion || "")}" data-sminionskill="${ms.skillMinionSkill != null ? ctx.escHtml(String(ms.skillMinionSkill)) : ""}" data-ssups="${ctx.escHtml(supListStr)}" title="Add ${ctx.escHtml(ms.name)} with all ${ms.supports.length} target supports to your PoB2 sim">+ Add w/ Links</button>` : ""}
                  <button type="button" class="btn btn-sm ${ms.supports.length ? "btn-ghost" : "btn-brass"} pg-add-guide-skill" data-sname="${ctx.escHtml(ms.name)}" data-srole="${ctx.escHtml(ms.role)}" data-sws="${Number(ms.weaponSet || 0)}" data-scount="${Math.max(1, Number(ms.count || 1))}" data-sminion="${ctx.escHtml(ms.skillMinion || "")}" data-sminionskill="${ms.skillMinionSkill != null ? ctx.escHtml(String(ms.skillMinionSkill)) : ""}" data-ssups="" title="Add bare ${ctx.escHtml(ms.name)} gem">${ms.supports.length ? "+ Bare" : "+ Add Skill"}</button>
                </div>
              </div>
            </div>`;
          }).join("")}
        </div>

        <details style="margin-top:10px;">
          <summary class="dim" style="font-size:11px;cursor:pointer;">Advanced: Paste raw Ctrl+C Gem text</summary>
          <div style="display:flex;gap:6px;flex-wrap:wrap;margin-top:6px;align-items:center;">
            <textarea id="pasteGemRawInput" rows="2" class="mono-textarea" style="flex:1 1 220px;" placeholder="Paste a PoE 2 Ctrl+C Skill / Support / Spirit Gem here…">${ctx.escHtml(pobPasteGemDraft)}</textarea>
            <select id="scanGemGroupSel" class="pob-cfg-select" aria-label="Target skill group">
              <option value="">Target: Last Scanned / Auto</option>
              ${groups.map((grp, gi) => `<option value="${gi}">Group #${gi + 1}: ${ctx.escHtml((grp.gems && grp.gems[0] ? grp.gems[0].name : grp.label) || `Group ${gi + 1}`)}</option>`).join("")}
            </select>
            <button id="scanGemRawBtn" class="btn btn-sm btn-green" type="button" ${pobSkillsLoading ? "disabled" : ""}>Scan Gem</button>
          </div>
        </details>
      `;

      const cleanDraftForSave = () => sanitizeSkillDraftForSave(pobSkillsDraft);

      const emptyImpBtn = document.getElementById("skillsEmptyImportBtn");
      if (emptyImpBtn) emptyImpBtn.onclick = () => ctx.openSyncCenter(true, true);
      const emptyStartersBtn = document.getElementById("skillsEmptyStartersBtn");
      if (emptyStartersBtn) {
        emptyStartersBtn.onclick = () => ctx.openStarterBrowser({
          className: ctx.hasLoadedCharacter()
            ? ctx.getActiveClassLabel()
            : ((ctx.state && ctx.state.onboardingClass) || "All")
        });
      }

      const applyDraftNow = (toastMsg) => {
        const cleaned = cleanDraftForSave();
        if (!cleaned.length) {
          postPobSkills({ clearForScan: true }, "Cleared all skills");
        } else {
          postPobSkills({ skills: cleaned }, toastMsg || "Updated PoB2 skills");
        }
      };

      const wireGemPicker = (inp, menu, filterFn, onPick) => {
        if (!inp || !menu) return;
        let activeIdx = 0;
        let matches = [];
        const renderMenu = () => {
          const q = inp.value.trim().toLowerCase();
          const pool = pobGemCatalog.filter(filterFn);
          if (!q) {
            matches = pool.slice(0, 24);
          } else {
            const starts = [];
            const contains = [];
            for (const g of pool) {
              const nl = g.name.toLowerCase();
              if (nl.startsWith(q)) starts.push(g);
              else if (nl.includes(q) || (g.tags && g.tags.toLowerCase().includes(q))) contains.push(g);
            }
            matches = [...starts, ...contains].slice(0, 24);
          }
          activeIdx = 0;
          if (!matches.length) {
            menu.innerHTML = `<div class="dim" style="padding:8px 10px;font-size:11px;">${pobGemCatalog.length ? "No matching PoE 2 gems" : "Loading PoE 2 gem database…"}</div>`;
          } else {
            menu.innerHTML = matches.map((g, i) => {
              const gOrb = `<span class="socket-orb orb-${ctx.escHtml(g.color || "w")}"></span>`;
              const gIcon = g.isSupport
                ? (ctx.renderSkillGemArt(g.name, 18, true, gOrb) || gOrb)
                : (ctx.renderSkillGemArt(g.name, 18, false) || gOrb);
              return `
              <button type="button" class="gem-picker-item ${i === 0 ? "active" : ""}" data-pidx="${i}">
                <span class="gem-picker-item-left">
                  ${gIcon}
                  <b>${ctx.escHtml(g.name)}</b>
                  ${g.isSpirit ? `<span class="pill pill-blue pill-xs" style="font-size:9px;padding:0 4px;">Spirit</span>` : ""}
                  ${g.isLineage ? `<span class="pill pill-amber pill-xs" style="font-size:9px;padding:0 4px;" title="Lineage Support Gem">Lineage</span>` : ""}
                </span>
                <span class="gem-picker-item-meta">${g.tier ? `T${g.tier} · ` : ""}${ctx.escHtml(g.tags || g.gemType || "")}</span>
              </button>
            `;
            }).join("");
            menu.querySelectorAll(".gem-picker-item").forEach(btn => {
              btn.onmousedown = (ev) => {
                ev.preventDefault();
                const picked = matches[Number(btn.dataset.pidx)];
                if (picked) {
                  inp.value = "";
                  menu.style.display = "none";
                  onPick(picked);
                }
              };
            });
          }
          menu.style.display = "block";
        };
        inp.onfocus = renderMenu;
        inp.oninput = renderMenu;
        inp.onblur = () => { setTimeout(() => { menu.style.display = "none"; }, 140); };
        inp.onkeydown = (ev) => {
          if (ev.key === "ArrowDown" && matches.length) {
            ev.preventDefault();
            activeIdx = (activeIdx + 1) % matches.length;
            menu.querySelectorAll(".gem-picker-item").forEach((el, i) => el.classList.toggle("active", i === activeIdx));
            const actEl = menu.querySelector(".gem-picker-item.active");
            if (actEl) actEl.scrollIntoView({ block: "nearest" });
          } else if (ev.key === "ArrowUp" && matches.length) {
            ev.preventDefault();
            activeIdx = (activeIdx - 1 + matches.length) % matches.length;
            menu.querySelectorAll(".gem-picker-item").forEach((el, i) => el.classList.toggle("active", i === activeIdx));
            const actEl = menu.querySelector(".gem-picker-item.active");
            if (actEl) actEl.scrollIntoView({ block: "nearest" });
          } else if (ev.key === "Enter" && matches.length) {
            ev.preventDefault();
            const picked = matches[activeIdx] || matches[0];
            if (picked) {
              inp.value = "";
              menu.style.display = "none";
              onPick(picked);
            }
          } else if (ev.key === "Escape") {
            menu.style.display = "none";
            inp.blur();
          }
        };
      };

      // Wire top "+ Add Skill / Spirit Gem" picker
      wireGemPicker(
        document.getElementById("addSkillPickerInput"),
        document.getElementById("addSkillPickerMenu"),
        (g) => !g.isSupport,
        (picked) => {
          if (!Array.isArray(pobSkillsDraft)) pobSkillsDraft = [];
          if (pobSkillsDraft.length >= 20) { ctx.showToast("Maximum of 20 skill groups reached"); return; }
          const hasClear = pobSkillsDraft.some(gr => gr.enabled !== false && gr.role === "clear");
          const hasBoss = pobSkillsDraft.some(gr => gr.role === "boss");
          const role = picked.isSpirit ? "buff"
            : (!hasClear ? "clear"
            : (!hasBoss && isArcGuideSkillsActive() && /shockburst/i.test(picked.name) ? "boss" : ""));
          pobSkillsDraft.push({
            label: picked.name,
            role,
            enabled: true,
            includeInFullDPS: role === "clear",
            weaponSet: 0,
            gems: [{ name: picked.name, level: defaultGemLvl, quality: 0, enabled: true, count: 1 }]
          });
          applyDraftNow(`Added ${picked.name} (Lv ${defaultGemLvl})`);
        }
      );

      // Wire per-group "+ Add Support…" pickers
      body.querySelectorAll(".add-sup-picker-input").forEach(inp => {
        const gi = Number(inp.dataset.gi);
        const menu = body.querySelector(`.add-sup-picker-menu[data-gi="${gi}"]`);
        const existingNames = new Set(((pobSkillsDraft[gi] && pobSkillsDraft[gi].gems) || []).map(x => (x.name || "").toLowerCase()));
        wireGemPicker(
          inp,
          menu,
          (g) => g.isSupport && !existingNames.has(g.name.toLowerCase()),
          (picked) => {
            const grp = pobSkillsDraft[gi];
            if (!grp || grp.gems.length >= 10) return;
            grp.gems.push({ name: picked.name, level: 1, quality: 0, enabled: true, count: 1 });
            const leadName = (grp.gems[0] && grp.gems[0].name) || grp.label || "Skill";
            applyDraftNow(`Linked ${picked.name} → ${leadName}`);
          }
        );
      });

      const swapEffBtn = document.getElementById("swapEffQuickBtn");
      if (swapEffBtn) swapEffBtn.onclick = () => swapEleArmamentToEfficiency(swapEffBtn.dataset.tier || null);
      body.querySelectorAll(".pg-swap-eff").forEach(b => { b.onclick = () => swapEleArmamentToEfficiency(b.dataset.tier || "Efficiency I"); });
      const pasteInp = document.getElementById("pasteGemRawInput");
      if (pasteInp) pasteInp.oninput = () => { pobPasteGemDraft = pasteInp.value; };
      const tGuide = document.getElementById("toggleGuideTargetsG");
      if (tGuide) tGuide.onchange = () => { showGuideTargetsInGPanel = tGuide.checked; renderPobSkillsManager(true); };
      if (ctx.stageSwitcherMod) ctx.stageSwitcherMod.wire(body, ctx);
      const skNotesBtn = document.getElementById("skillsBuildNotesBtn");
      if (skNotesBtn) skNotesBtn.onclick = () => ctx.openBuildNotesModal();
      const onlyChgBtn = document.getElementById("toggleSkillsOnlyChangesBtn");
      if (onlyChgBtn) onlyChgBtn.onclick = () => { skillsDiffOnlyChanges = !skillsDiffOnlyChanges; renderPobSkillsManager(true); };
      const jumpMissBtn = document.getElementById("jumpMissingSkillsBtn");
      if (jumpMissBtn) {
        jumpMissBtn.onclick = () => {
          const el = document.getElementById("missingTargetSkillsSection");
          if (el) el.scrollIntoView({ behavior: "smooth", block: "start" });
        };
      }
      const resolveSubGemLevel = (nm) => {
        const m = lookupGemMeta(nm);
        return (m && m.isSupport === false) ? defaultGemLvl : 1;
      };
      body.querySelectorAll(".psg-en").forEach(el => { el.onchange = () => { pobSkillsDraft[Number(el.dataset.gi)].enabled = el.checked; applyDraftNow("Toggled skill group"); }; });
      body.querySelectorAll(".psg-fulldps").forEach(el => { el.onchange = () => { const gi = Number(el.dataset.gi); if (!pobSkillsDraft[gi]) return; pobSkillsDraft[gi].includeInFullDPS = el.checked; applyDraftNow(el.checked ? "Included in Full DPS" : "Excluded from Full DPS"); }; });
      body.querySelectorAll(".psg-role").forEach(el => { el.onchange = () => { pobSkillsDraft[Number(el.dataset.gi)].role = el.value; applyDraftNow("Updated skill role"); }; });
      body.querySelectorAll(".pg-sup-toggle").forEach(chip => {
        const toggleSup = (ev) => {
          if (ev.target && ev.target.closest && ev.target.closest(".pg-del, .pg-upgrade-sup")) return;
          const gi = Number(chip.dataset.gi);
          const gmi = Number(chip.dataset.gmi);
          const grp = pobSkillsDraft[gi];
          if (!grp || !grp.gems || !grp.gems[gmi]) return;
          const nextEn = grp.gems[gmi].enabled === false;
          grp.gems[gmi].enabled = nextEn;
          applyDraftNow(`${nextEn ? "Enabled" : "Disabled"} ${grp.gems[gmi].name || "support"}`);
        };
        chip.onclick = toggleSup;
        chip.onkeydown = (ev) => {
          if (ev.target && ev.target.closest && ev.target.closest(".pg-del, .pg-upgrade-sup")) return;
          if (ev.key === "Enter" || ev.key === " ") { ev.preventDefault(); toggleSup(ev); }
        };
      });
      body.querySelectorAll(".psg-ws-pill").forEach(btn => {
        btn.onclick = () => {
          const gi = Number(btn.dataset.gi);
          pobSkillsDraft[gi].weaponSet = Number(btn.dataset.ws) || 0;
          applyDraftNow("Updated weapon set");
        };
      });
      body.querySelectorAll(".pg-upgrade-sup").forEach(btn => {
        btn.onclick = () => {
          const gi = Number(btn.dataset.gi);
          const gmi = Number(btn.dataset.gmi);
          const gname = btn.dataset.gname;
          const grp = pobSkillsDraft[gi];
          if (!grp || !grp.gems || !grp.gems[gmi] || !gname) return;
          const oldName = grp.gems[gmi].name;
          grp.gems[gmi] = sanitizeGemForSave({ ...grp.gems[gmi], name: gname });
          applyDraftNow(`Upgraded ${oldName} → ${gname}`);
        };
      });
      body.querySelectorAll(".pg-add-ghost, .pg-mana-quick").forEach(btn => {
        btn.onclick = () => {
          const gi = Number(btn.dataset.gi);
          const gname = btn.dataset.gname;
          const grp = pobSkillsDraft[gi];
          if (!grp || !gname || grp.gems.length >= 10) return;
          if (grp.gems.some(x => (x.name || "").toLowerCase() === gname.toLowerCase())) return;
          grp.gems.push({ name: gname, level: resolveSubGemLevel(gname), quality: 0, enabled: true, count: 1 });
          applyDraftNow(`Linked ${gname} → ${(grp.gems[0] && grp.gems[0].name) || grp.label}`);
        };
      });
      body.querySelectorAll(".pg-sync-row-target").forEach(btn => {
        btn.onclick = () => {
          const gi = Number(btn.dataset.gi);
          const tname = btn.dataset.tname || "";
          const grp = pobSkillsDraft[gi];
          const rDiffRow = rowDiffByGi.get(gi);
          const targetMatch = (rDiffRow && rDiffRow.guideMatch) || findTargetForSkill(tname || (grp && grp.gems && grp.gems[0] && grp.gems[0].name) || "");
          if (!grp || !grp.gems || !grp.gems[0] || !targetMatch) return;
          const leadBase = grp.gems[0];
          const isTgtSpectre = isSpectreSkillName(targetMatch.name);
          const leadGem = sanitizeGemForSave({
            ...leadBase,
            ...(isTgtSpectre ? { name: targetMatch.name } : {}),
            count: Math.max(1, Number(leadBase.count || 1) > 1 ? Number(leadBase.count) : Number(targetMatch.count || 1)),
            ...((isTgtSpectre && targetMatch.skillMinion)
              ? { skillMinion: targetMatch.skillMinion }
              : (leadBase.skillMinion || targetMatch.skillMinion ? { skillMinion: leadBase.skillMinion || targetMatch.skillMinion } : {})),
            ...((isTgtSpectre && targetMatch.skillMinionSkill != null)
              ? { skillMinionSkill: targetMatch.skillMinionSkill }
              : (leadBase.skillMinionSkill != null ? { skillMinionSkill: leadBase.skillMinionSkill } : (targetMatch.skillMinionSkill != null ? { skillMinionSkill: targetMatch.skillMinionSkill } : {})))
          });
          if (isTgtSpectre) grp.label = targetMatch.name;
          grp.gems = [
            leadGem,
            ...(targetMatch.supports || []).map(sp => sanitizeGemForSave({
              name: sp.name,
              level: resolveSubGemLevel(sp.name),
              quality: 0,
              enabled: true,
              count: Math.max(1, Number(sp.count || 1))
            }))
          ];
          applyDraftNow(`Synced ${leadGem.name} to ${(targetMatch.supports || []).length} target links`);
        };
      });
      body.querySelectorAll(".pg-add-guide-skill").forEach(btn => {
        btn.onclick = () => {
          const sname = btn.dataset.sname;
          const srole = btn.dataset.srole || "";
          const sws = Number(btn.dataset.sws || 0);
          const scount = Math.max(1, Math.min(30, Math.round(Number(btn.dataset.scount || 1))));
          const sminion = String(btn.dataset.sminion || "").trim();
          const sminionskillRaw = btn.dataset.sminionskill;
          const rawSups = String(btn.dataset.ssups || "").trim();
          const extraSups = rawSups ? rawSups.split("||").map(x => x.trim()).filter(Boolean) : [];
          if (!sname) return;
          if (!Array.isArray(pobSkillsDraft)) pobSkillsDraft = [];
          if (pobSkillsDraft.length >= 20) { ctx.showToast("Maximum of 20 skill groups reached"); return; }
          const leadGemObj = { name: sname, level: defaultGemLvl, quality: 0, enabled: true, count: scount };
          if (sminion) leadGemObj.skillMinion = sminion;
          if (sminionskillRaw !== undefined && sminionskillRaw !== "" && Number.isFinite(Number(sminionskillRaw))) {
            leadGemObj.skillMinionSkill = Number(sminionskillRaw);
          }
          pobSkillsDraft.push({
            label: sname,
            role: srole,
            enabled: true,
            includeInFullDPS: srole === "clear",
            weaponSet: sws,
            gems: [
              leadGemObj,
              ...extraSups.map(spName => ({ name: spName, level: resolveSubGemLevel(spName), quality: 0, enabled: true, count: 1 }))
            ]
          });
          applyDraftNow(extraSups.length ? `Added ${sname}${scount > 1 ? ` ×${scount}` : ""} + ${extraSups.length} target links` : `Added ${sname}${scount > 1 ? ` ×${scount}` : ""} (Lv ${defaultGemLvl})`);
        };
      });
      body.querySelectorAll(".pg-lvl").forEach(el => { el.onchange = () => { pobSkillsDraft[Number(el.dataset.gi)].gems[Number(el.dataset.gmi)].level = Math.max(0, Math.min(40, Number(el.value) || 0)); applyDraftNow("Updated gem level"); }; });
      body.querySelectorAll(".pg-qual").forEach(el => { el.onchange = () => { pobSkillsDraft[Number(el.dataset.gi)].gems[Number(el.dataset.gmi)].quality = Math.max(0, Math.min(30, Number(el.value) || 0)); applyDraftNow("Updated gem quality"); }; });
      body.querySelectorAll(".pg-cnt").forEach(el => { el.onchange = () => { pobSkillsDraft[Number(el.dataset.gi)].gems[Number(el.dataset.gmi)].count = Math.max(1, Math.min(30, Math.round(Number(el.value) || 1))); applyDraftNow("Updated active skill count"); }; });
      const qDetails = document.getElementById("skillsPriorityQueueDetails");
      if (qDetails) qDetails.ontoggle = () => { skillsPriorityQueueOpen = qDetails.open; };
      const qMoreBtn = document.getElementById("skillsQueueToggleMoreBtn");
      if (qMoreBtn) qMoreBtn.onclick = () => { skillsQueueShowAllMissing = !skillsQueueShowAllMissing; renderPobSkillsManager(true); };
      body.querySelectorAll(".pg-quick-lvl").forEach(btn => {
        btn.onclick = (ev) => {
          ev.stopPropagation();
          const gi = Number(btn.dataset.gi);
          const tLvl = Math.max(1, Math.min(20, Number(btn.dataset.targetLvl) || defaultGemLvl));
          const grp = pobSkillsDraft[gi];
          if (!grp || !grp.gems || !grp.gems[0]) return;
          grp.gems[0].level = tLvl;
          applyDraftNow(`Previewed ${grp.gems[0].name} at Lv ${tLvl}`);
        };
      });
      body.querySelectorAll(".pg-quick-qual").forEach(btn => {
        btn.onclick = (ev) => {
          ev.stopPropagation();
          const gi = Number(btn.dataset.gi);
          const tQual = Math.max(0, Math.min(30, Number(btn.dataset.targetQual) || 20));
          const grp = pobSkillsDraft[gi];
          if (!grp || !grp.gems || !grp.gems[0]) return;
          grp.gems[0].quality = tQual;
          applyDraftNow(`Previewed ${grp.gems[0].name} at ${tQual}% Quality`);
        };
      });
      body.querySelectorAll(".pg-q-add-sup").forEach(btn => {
        btn.onclick = (ev) => {
          ev.stopPropagation();
          const gi = Number(btn.dataset.gi);
          const gname = btn.dataset.gname;
          const grp = pobSkillsDraft[gi];
          if (!grp || !gname || grp.gems.length >= 10) return;
          if (grp.gems.some(x => (x.name || "").toLowerCase() === gname.toLowerCase())) return;
          grp.gems.push({ name: gname, level: resolveSubGemLevel(gname), quality: 0, enabled: true, count: 1 });
          applyDraftNow(`Linked ${gname} → ${(grp.gems[0] && grp.gems[0].name) || grp.label}`);
        };
      });
      body.querySelectorAll(".pg-q-upg-sup").forEach(btn => {
        btn.onclick = (ev) => {
          ev.stopPropagation();
          const gi = Number(btn.dataset.gi);
          const gmi = Number(btn.dataset.gmi);
          const gname = btn.dataset.gname;
          const grp = pobSkillsDraft[gi];
          if (!grp || !grp.gems || !grp.gems[gmi] || !gname) return;
          const oldName = grp.gems[gmi].name;
          grp.gems[gmi] = sanitizeGemForSave({ ...grp.gems[gmi], name: gname });
          applyDraftNow(`Upgraded ${oldName} → ${gname}`);
        };
      });
      body.querySelectorAll(".pg-q-toggle-off").forEach(btn => {
        btn.onclick = (ev) => {
          ev.stopPropagation();
          const gi = Number(btn.dataset.gi);
          const grp = pobSkillsDraft[gi];
          if (!grp) return;
          grp.enabled = false;
          applyDraftNow(`Disabled ${(grp.gems && grp.gems[0] && grp.gems[0].name) || "Spirit Buff"}`);
        };
      });
      body.querySelectorAll(".poe2-gem-q-row").forEach(row => {
        const jump = (ev) => {
          if (ev.target && ev.target.closest && ev.target.closest("button")) return;
          const gi = Number(row.dataset.qGi);
          const kind = row.dataset.qKind || "";
          if (Number.isInteger(gi) && gi >= 0) {
            focusSkillRowInGMenu(gi);
          } else if (kind === "missing-skill" || kind === "gated-skill") {
            const el = document.getElementById("missingTargetSkillsSection");
            if (el) el.scrollIntoView({ behavior: "smooth", block: "start" });
          }
        };
        row.onclick = jump;
        row.onkeydown = (ev) => { if (ev.key === "Enter" || ev.key === " ") { ev.preventDefault(); jump(ev); } };
      });
      body.querySelectorAll(".psg-del-grp").forEach(b => {
        b.onclick = () => {
          const removed = pobSkillsDraft.splice(Number(b.dataset.gi), 1)[0];
          const nm = (removed && removed.gems && removed.gems[0] && removed.gems[0].name) || "skill";
          applyDraftNow(`Removed ${nm}`);
        };
      });
      body.querySelectorAll(".pg-del").forEach(b => {
        b.onclick = (ev) => {
          ev.stopPropagation();
          const grp = pobSkillsDraft[Number(b.dataset.gi)];
          if (!grp) return;
          const removed = grp.gems.splice(Number(b.dataset.gmi), 1)[0];
          applyDraftNow(`Removed ${(removed && removed.name) || "support"}`);
        };
      });
      const resetFilterBtn = document.getElementById("skillsResetFilterBtn");
      if (resetFilterBtn) {
        resetFilterBtn.onclick = () => {
          skillsViewFilter = "all";
          skillsSearchQuery = "";
          skillsDiffOnlyChanges = false;
          const skInp = document.getElementById("skillsSearchInput");
          const skClr = document.getElementById("skillsSearchClear");
          const skKbd = document.getElementById("skillsSearchKbd");
          if (skInp) skInp.value = "";
          if (skClr) skClr.style.display = "none";
          if (skKbd) skKbd.style.display = "inline-block";
          renderPobSkillsManager(true);
        };
      }
      const scanBtn = document.getElementById("scanGemRawBtn");
      if (scanBtn) {
        scanBtn.onclick = async () => {
          const rawEl = document.getElementById("pasteGemRawInput");
          const rawTxt = rawEl ? rawEl.value.trim() : "";
          pobPasteGemDraft = rawTxt;
          if (!rawTxt) { ctx.showToast("Copy a PoE 2 Skill/Support/Spirit Gem (Ctrl+C) and paste it first"); return; }
          const grpSel = document.getElementById("scanGemGroupSel");
          const payload = { parseGemRaw: rawTxt };
          if (grpSel && grpSel.value !== "") payload.groupIndex = Number(grpSel.value);
          postPobSkills(payload, "Scanned gem into PoB2");
        };
      }

      const focusSkillRowInGMenu = (origIdx) => {
        const highlightRow = () => {
          const row = body.querySelector(`.poe2-skill-row[data-skill-gi="${origIdx}"]`);
          if (!row) return;
          row.scrollIntoView({ behavior: "smooth", block: "center" });
          const prevBorder = row.style.borderColor;
          const prevShadow = row.style.boxShadow;
          row.style.borderColor = "var(--gold-bright, #e8c57b)";
          row.style.boxShadow = "0 0 0 1px rgba(232,197,123,0.48), 0 0 18px rgba(200,158,79,0.22)";
          setTimeout(() => {
            row.style.borderColor = prevBorder;
            row.style.boxShadow = prevShadow;
          }, 1200);
        };
        if (!body.querySelector(`.poe2-skill-row[data-skill-gi="${origIdx}"]`)) {
          skillsViewFilter = "all";
          skillsSearchQuery = "";
          skillsDiffOnlyChanges = false;
          const skInp = document.getElementById("skillsSearchInput");
          const skClr = document.getElementById("skillsSearchClear");
          const skKbd = document.getElementById("skillsSearchKbd");
          if (skInp) skInp.value = "";
          if (skClr) skClr.style.display = "none";
          if (skKbd) skKbd.style.display = "inline-block";
          renderPobSkillsManager(true);
          requestAnimationFrame(highlightRow);
        } else {
          highlightRow();
        }
      };

      const syncAllTargetLinks = () => {
        if (!hasTargetSkills) return;
        let changedCnt = 0;
        for (const [gi, rDiff] of rowDiffByGi.entries()) {
          if (!rDiff || rDiff.status !== "needs-work" || !rDiff.guideMatch) continue;
          const grp = pobSkillsDraft[gi];
          if (!grp || !grp.gems || !grp.gems[0]) continue;
          const tm = rDiff.guideMatch;
          const leadBase = grp.gems[0];
          const isTgtSpectre = isSpectreSkillName(tm.name);
          const leadGem = sanitizeGemForSave({
            ...leadBase,
            ...(isTgtSpectre ? { name: tm.name } : {}),
            count: Math.max(1, Number(leadBase.count || 1) > 1 ? Number(leadBase.count) : Number(tm.count || 1)),
            ...((isTgtSpectre && tm.skillMinion)
              ? { skillMinion: tm.skillMinion }
              : (leadBase.skillMinion || tm.skillMinion ? { skillMinion: leadBase.skillMinion || tm.skillMinion } : {})),
            ...((isTgtSpectre && tm.skillMinionSkill != null)
              ? { skillMinionSkill: tm.skillMinionSkill }
              : (leadBase.skillMinionSkill != null ? { skillMinionSkill: leadBase.skillMinionSkill } : (tm.skillMinionSkill != null ? { skillMinionSkill: tm.skillMinionSkill } : {})))
          });
          if (isTgtSpectre) grp.label = tm.name;
          grp.gems = [
            leadGem,
            ...(tm.supports || []).map(sp => sanitizeGemForSave({
              name: sp.name,
              level: resolveSubGemLevel(sp.name),
              quality: 0,
              enabled: true,
              count: Math.max(1, Number(sp.count || 1))
            }))
          ];
          changedCnt++;
        }
        for (const mg of missingGuideSkills) {
          if (pobSkillsDraft.length >= 20) break;
          const leadObj = { name: mg.name, level: defaultGemLvl, quality: 0, enabled: true, count: Math.max(1, Number(mg.count || 1)) };
          if (mg.skillMinion) leadObj.skillMinion = mg.skillMinion;
          if (mg.skillMinionSkill != null) leadObj.skillMinionSkill = mg.skillMinionSkill;
          pobSkillsDraft.push({
            label: mg.name,
            role: mg.role || "",
            enabled: true,
            includeInFullDPS: mg.role === "clear",
            weaponSet: Number(mg.weaponSet || 0),
            gems: [
              leadObj,
              ...(mg.supports || []).map(sp => sanitizeGemForSave({
                name: sp.name,
                level: resolveSubGemLevel(sp.name),
                quality: 0,
                enabled: true,
                count: Math.max(1, Number(sp.count || 1))
              }))
            ]
          });
          changedCnt++;
        }
        if (changedCnt > 0) {
          applyDraftNow(`Synced ${changedCnt} target skill group${changedCnt === 1 ? "" : "s"}`);
        } else {
          ctx.pollPobCharacterSheet(true);
          ctx.showToast("All target skill links are already synced!");
        }
      };

      // Render Right Sticky Rail (Links / Spirit Sim · 132px Spirit Ring · Top 3 Fix Cards · Boss Rotation Dock)
      renderSkillsInspectorRail({
        groups, spInfo, manaInfo, clearNameForMana, curLvl, hasEleArm, hasEff1, hasEff2, clarityTarget,
        missingGuideSkills, targetDiffSummary, cntG, cntR, cntB, arcMerc, applyDraftNow,
        syncAllTargetLinks,
        onSelectSkillRow: focusSkillRowInGMenu
      });
    }

    // =========================================================================
    // RIGHT STICKY RAIL (LINKS / SPIRIT SIM · RING GAUGE · BOSS ROTATION)
    // =========================================================================
    function renderSkillsInspectorRail({ groups, spInfo, manaInfo, clearNameForMana, curLvl, hasEleArm = false, hasEff1 = false, hasEff2 = false, clarityTarget = { idx: -1, hasClarityAnywhere: false, buffName: "" }, missingGuideSkills = [], targetDiffSummary = null, cntG = 0, cntR = 0, cntB = 0, arcMerc = false, applyDraftNow = null, syncAllTargetLinks = null, onSelectSkillRow = null }) {
      const rail = document.getElementById("skillsInspectorRail");
      const vfGrp = document.getElementById("skillsViewFilterGroup");
      if (vfGrp) {
        vfGrp.querySelectorAll("[data-skview]").forEach(b => {
          const isAct = b.dataset.skview === skillsViewFilter;
          b.classList.toggle("active", isAct);
          b.setAttribute("aria-selected", String(isAct));
          b.onclick = () => {
            skillsViewFilter = b.dataset.skview || "all";
            renderPobSkillsManager(true);
          };
        });
      }

      // Sync Right Rail Top 2-Tab Bar: Links (N) | Spirit Sim
      const activeLinksCnt = (groups || []).filter(g => g && g.enabled !== false && Array.isArray(g.gems) && g.gems[0]).length;
      const linksTabBtn = document.getElementById("skillsRailLinksTab");
      const spiritTabBtn = document.getElementById("skillsRailSpiritTab");
      if (linksTabBtn) {
        linksTabBtn.textContent = `Links (${activeLinksCnt})`;
        linksTabBtn.classList.toggle("active", skillsRailTab === "links");
        linksTabBtn.setAttribute("aria-selected", String(skillsRailTab === "links"));
        linksTabBtn.onclick = () => { skillsRailTab = "links"; renderPobSkillsManager(true); };
      }
      if (spiritTabBtn) {
        spiritTabBtn.classList.toggle("active", skillsRailTab === "spirit");
        spiritTabBtn.setAttribute("aria-selected", String(skillsRailTab === "spirit"));
        spiritTabBtn.onclick = () => { skillsRailTab = "spirit"; renderPobSkillsManager(true); };
      }
      if (!rail) return;

      const icons = window.ICONS || window.ARC_ICONS || {};
      const emblemFor = (key, sizePx = 22) => ctx.resolveSkillMedallionVisual(key || "default", sizePx, "default");
      const spUsed = Number(spInfo && spInfo.used) || 0;
      const spTot = Number(spInfo && spInfo.total) || 0;
      const spFree = Number(spInfo && spInfo.free) || 0;
      const spPct = spTot > 0 ? Math.min(100, Math.round((spUsed / spTot) * 100)) : (spUsed > 0 ? 100 : 0);
      const isOom = !!(manaInfo && manaInfo.burn > 0 && manaInfo.net < 0);
      const effTier = curLvl >= 45 ? "Efficiency II" : "Efficiency I";

      // Top 3 Actionable Fix Cards with PoE 2 skillEmblem icons (prioritizing Target Gem Changes + Critical Alerts!)
      const recs = [];
      if (spInfo && spInfo.overcap) {
        recs.push({
          title: "Resolve Spirit Overcap",
          sub: `${spUsed}/${spTot} Sp (${spFree} deficit)`,
          pill: "Fix Buff",
          pillCls: "is-crimson",
          emblemKey: "clarity",
          action: "open_spirit_sim"
        });
      }
      if (isOom && !hasEff2 && (hasEleArm || (hasEff1 && curLvl >= 45)) && (!targetDiffSummary || recs.length < 1)) {
        recs.push({
          title: hasEff1 && curLvl >= 45 ? `Upgrade → Efficiency II` : `${effTier} Swap`,
          sub: clearNameForMana,
          pill: "Solves OOM",
          pillCls: "is-crimson",
          emblemKey: "efficiency",
          action: "mana_fix"
        });
      } else if (isOom && (!targetDiffSummary || recs.length < 1)) {
        recs.push({
          title: "Mana Sustain Deficit",
          sub: `${clearNameForMana} (${manaInfo.net.toFixed(1)}/s)`,
          pill: "Check Mana",
          pillCls: "is-crimson",
          emblemKey: clearNameForMana,
          action: "focus_active"
        });
      }
      if (targetDiffSummary) {
        if (targetDiffSummary.missingSkills > 0) {
          const previewNames = (missingGuideSkills || []).slice(0, 2).map(s => s.name).join(", ");
          recs.push({
            title: `Add ${targetDiffSummary.missingSkills} Target Skill${targetDiffSummary.missingSkills === 1 ? "" : "s"}`,
            sub: previewNames || targetDiffSummary.sourceLabel,
            pill: "Cut / Add",
            pillCls: "is-violet",
            emblemKey: (missingGuideSkills && missingGuideSkills[0] && missingGuideSkills[0].name) || "default",
            action: "jump_missing_skills"
          });
        }
        if (targetDiffSummary.supportChanges > 0) {
          const swNames = (targetDiffSummary.mismatchSkillNames || []).slice(0, 2).join(", ");
          recs.push({
            title: `${targetDiffSummary.supportChanges} Support Swap${targetDiffSummary.supportChanges === 1 ? "" : "s"}`,
            sub: swNames || "Check Swap Out / Swap In tags",
            pill: targetDiffSummary.wrongSups > 0 ? `${targetDiffSummary.wrongSups} Drop` : `${targetDiffSummary.missingSups} Add`,
            pillCls: "is-gold",
            emblemKey: (targetDiffSummary.mismatchSkillNames && targetDiffSummary.mismatchSkillNames[0]) || "default",
            action: "jump_first_mismatch"
          });
        }
        if (targetDiffSummary.offTargetSkills > 0 && recs.length < 3) {
          const dropNames = (targetDiffSummary.offTargetSkillNames || []).slice(0, 2).join(", ");
          recs.push({
            title: `${targetDiffSummary.offTargetSkills} Off-Target Skill${targetDiffSummary.offTargetSkills === 1 ? "" : "s"}`,
            sub: dropNames || "Not in target build",
            pill: "Drop",
            pillCls: "is-crimson",
            emblemKey: (targetDiffSummary.offTargetSkillNames && targetDiffSummary.offTargetSkillNames[0]) || "default",
            action: "jump_first_off_target"
          });
        }
      }
      if (recs.length < 3) {
        if (!(spInfo && spInfo.overcap)) {
          if (isOom && clarityTarget && clarityTarget.idx >= 0 && !clarityTarget.hasClarityAnywhere && spFree >= 10) {
            recs.push({
              title: spFree >= 20 ? "Clarity II" : "Clarity I",
              sub: clarityTarget.buffName || "Spirit Buff",
              pill: spFree >= 20 ? "+20 Sp" : "+10 Sp",
              pillCls: "is-cyan",
              emblemKey: "clarity",
              action: "add_clarity"
            });
          } else {
            recs.push({
              title: spInfo && spInfo.zeroHeadroom ? "0 Spirit Headroom" : "Spirit Headroom OK",
              sub: `${spFree} Sp available`,
              pill: `${spUsed}/${spTot} Sp`,
              pillCls: spInfo && spInfo.zeroHeadroom ? "is-gold" : "is-violet",
              emblemKey: "wind dancer",
              action: "open_spirit_sim"
            });
          }
        }
      }
      if (recs.length < 3) {
        const leadClear = (groups || []).find(g => g.enabled !== false && (g.role === "clear" || g.role === "boss")) || (groups || [])[0];
        const supCount = leadClear && Array.isArray(leadClear.gems) ? Math.max(0, leadClear.gems.length - 1) : 0;
        const leadName = (leadClear && leadClear.gems && leadClear.gems[0] && leadClear.gems[0].name) || clearNameForMana;
        recs.push({
          title: supCount < 4 ? "Open 5th Link" : "Gem Quality 20%",
          sub: leadName,
          pill: supCount < 4 ? `${supCount}/5 Links` : "Max DPS",
          pillCls: "is-gold",
          emblemKey: leadName,
          action: "focus_active"
        });
      }
      if (recs.length < 3) {
        const liveAscRail = String((ctx.pobSheet && ctx.pobSheet.ascendancyName) || ctx.state.charClass || "").toLowerCase();
        if (liveAscRail.includes("gemling") && !(cntR >= 10 && cntR === cntG && cntG === cntB)) {
          recs.push({
            title: "Gem Studded 10/10/10",
            sub: `Live ${cntR}R · ${cntG}G · ${cntB}B`,
            pill: "Balance R/G/B",
            pillCls: "is-gold",
            emblemKey: "wind dancer",
            action: "focus_all"
          });
        } else {
          recs.push({
            title: `${activeLinksCnt} Active Skill Links`,
            sub: targetDiffSummary ? `All ${targetDiffSummary.totalTargetSkills} target skills matched` : "F6 + Ctrl+C scans gems live",
            pill: targetDiffSummary ? "Synced" : "PoB2 Live",
            pillCls: "is-cyan",
            emblemKey: clearNameForMana,
            action: "focus_all"
          });
        }
      }

      // Boss Rotation 3-Slot Emblem Dock (includes Spirit-reserving Minions/Spectres as active combat skills!)
      const activeNonBuffs = (groups || []).map((g, gi) => ({ g, gi })).filter(({ g }) => {
        if (!g || g.enabled === false || !g.gems || !g.gems[0]) return false;
        const nm = g.gems[0].name || "";
        const meta = lookupGemMeta(nm);
        if (isActiveMinionSkillNameGlobal(nm, meta)) return true;
        return g.role !== "buff" && !(meta && meta.isSpirit) && getBaseSpiritCostForSkillName(nm) === 0 && !/virtuous barrier|blasphemy/i.test(nm);
      });
      const pickRot = [];
      const pushUnique = (entry, fallbackKey) => {
        if (!entry || !entry.g || !entry.g.gems || !entry.g.gems[0]) return;
        const nm = entry.g.gems[0].name;
        if (pickRot.some(x => x.name.toLowerCase() === nm.toLowerCase())) return;
        const tone = /shockburst|grenade|burst/i.test(nm) ? "is-amber"
          : (/voltaic|galvanic|mark|lightning|frost|cold/i.test(nm) ? "is-cyan"
          : (/herald|chaos|curse|hex/i.test(nm) ? "is-violet" : "is-gold"));
        const shortNm = nm.split(" ").slice(0, 2).join(" ");
        pickRot.push({ name: nm, shortName: shortNm, gi: entry.gi, key: fallbackKey, tone });
      };
      pushUnique(activeNonBuffs.find(({ g }) => g.role === "clear") || activeNonBuffs[0], "1");
      pushUnique(activeNonBuffs.find(({ g }) => /mark|curse|exposure|voltaic|galvanic|reload|orb of storms/i.test(g.gems[0].name)), "2");
      pushUnique(activeNonBuffs.find(({ g }) => g.role === "boss") || activeNonBuffs[1] || activeNonBuffs[0], "3");
      for (const entry of activeNonBuffs) {
        if (pickRot.length >= 3) break;
        pushUnique(entry, String(pickRot.length + 1));
      }

      // Build middle section for either 'Links' tab OR 'Spirit Sim' tab
      let middleHtml = "";
      if (skillsRailTab === "spirit") {
        const buffGroups = (groups || []).map((g, gi) => ({ g, gi })).filter(({ g }) => {
          if (!g || !g.gems || !g.gems[0]) return false;
          const nm = g.gems[0].name || "";
          const leadMeta = lookupGemMeta(nm);
          return g.role === "buff" || !!(leadMeta && leadMeta.isSpirit) || getEffectiveBaseSpiritCost(g.gems[0]) > 0 || /virtuous barrier|blasphemy/i.test(nm);
        });
        middleHtml = `
          <div class="omen-rec-list">
            <div style="display:flex;align-items:center;justify-content:space-between;font-size:11px;color:var(--text-2);padding:0 2px;">
              <span style="font-weight:700;text-transform:uppercase;letter-spacing:.05em;color:var(--gold-bright);">Spirit Buffs</span>
              <span class="num">${spFree >= 0 ? `${spFree} Sp free` : `${spFree} OVERCAP`}</span>
            </div>
            ${buffGroups.length ? buffGroups.map(({ g, gi }) => {
              const lead = g.gems[0];
              const spSum = computeSkillGroupSpiritSummary(lead, g.gems.slice(1));
              const baseSp = spSum.baseSp;
              const countN = spSum.countN;
              const perUnitSp = spSum.perUnitSp;
              const extraSp = spSum.extraSp;
              const totSp = spSum.totalSp;
              const isOn = g.enabled !== false;
              const unitDesc = extraSp > 0 ? `Base ${baseSp} + ${extraSp} sup` : (extraSp < 0 ? `Base ${baseSp} ${extraSp} sup` : `Base ${baseSp}`);
              const supDesc = countN > 1 ? `${countN}× ${perUnitSp} Sp (${unitDesc})` : `${unitDesc} Spirit`;
              return `<label class="omen-rec-card" style="padding:8px 10px;opacity:${isOn ? "1" : "0.55"};">
                <span class="omen-rec-icon ${isOn ? (spInfo && spInfo.overcap ? "is-crimson" : "is-violet") : ""}">${emblemFor(lead.name)}</span>
                <div class="omen-rec-info">
                  <div class="omen-rec-title">${ctx.escHtml(lead.name)}${countN > 1 ? ` <span class="dim num">×${countN}</span>` : ""}</div>
                  <div class="omen-rec-sub">${supDesc}</div>
                </div>
                <span class="omen-rec-pill ${isOn ? (spInfo && spInfo.overcap ? "is-crimson" : "is-violet") : ""} num">${totSp} Sp</span>
                <input type="checkbox" class="sk-rail-sp-toggle" data-gi="${gi}" ${isOn ? "checked" : ""} style="accent-color:var(--gold);cursor:pointer;margin-left:2px;" />
              </label>`;
            }).join("") : `<div class="omen-empty-state" style="padding:12px 10px;"><span>No persistent Spirit buffs or minions equipped yet.</span></div>`}
          </div>
        `;
      } else {
        middleHtml = `
          <div class="omen-rec-list">
            ${recs.slice(0, 3).map((rc, idx) => `
              <div class="omen-rec-card" tabindex="0" role="button" data-rec-act="${ctx.escHtml(rc.action)}" data-rec-idx="${idx}">
                <span class="omen-rec-icon ${ctx.escHtml(rc.pillCls)}">${emblemFor(rc.emblemKey)}</span>
                <div class="omen-rec-info">
                  <div class="omen-rec-title">${ctx.escHtml(rc.title)}</div>
                  <div class="omen-rec-sub">· ${ctx.escHtml(rc.sub)}</div>
                </div>
                <span class="omen-rec-pill ${ctx.escHtml(rc.pillCls)}">${ctx.escHtml(rc.pill)}</span>
              </div>
            `).join("")}
          </div>
        `;
      }

      const rotCaption = pickRot.length ? pickRot.map(s => s.shortName).join(" → ") : "Assign Clear / Boss skills";

      const hasTargetDiffPending = Boolean(targetDiffSummary && (targetDiffSummary.supportChanges > 0 || targetDiffSummary.missingSkills > 0));
      const canSwapEleToEff = Boolean(isOom && !hasEff2 && (hasEleArm || (hasEff1 && curLvl >= 45)));
      const primaryCtaLabel = hasTargetDiffPending
        ? "Sync All Target Links"
        : (canSwapEleToEff ? "Apply Mana Fix" : "Refresh PoB2");

      rail.innerHTML = `
        <div class="omen-spirit-hero">
          ${ctx.renderRingGaugeHtml({
            pct: spPct,
            valueText: `${spUsed} / ${spTot} Sp`,
            subText: spInfo && spInfo.overcap ? "Spirit Overcap" : "Allocated Spirit",
            size: 132,
            large: true,
            danger: Boolean(spInfo && spInfo.overcap),
            idSuffix: "skillSp"
          })}
          <button id="skillsRailPrimaryCta" type="button" class="btn btn-gold-cta" style="width:100%;justify-content:center;">
            ${ctx.escHtml(primaryCtaLabel)}
          </button>
        </div>

        ${middleHtml}

        <div class="omen-rotation-dock">
          <div class="omen-rot-hdr">
            ${icons.rotationCrest || ""}
            <span>Boss Rotation</span>
          </div>
          <div class="omen-rot-slots">
            ${[0, 1, 2].map(i => {
              const slot = pickRot[i];
              if (!slot) {
                return `<div class="omen-rot-item" style="display:flex;flex-direction:column;align-items:center;gap:4px;flex:1;min-width:68px;">
                  <div class="omen-rot-tile" style="opacity:0.42;border-style:dashed;cursor:default;" title="Empty rotation slot"><span style="font-size:10px;color:var(--muted);">—</span></div>
                  <span style="font-size:10px;color:var(--muted);">Empty</span>
                </div>`;
              }
              return `<div class="omen-rot-item" style="display:flex;flex-direction:column;align-items:center;gap:4px;flex:1;min-width:68px;">
                <button type="button" class="omen-rot-tile ${ctx.escHtml(slot.tone)}" data-rot-gi="${slot.gi}" title="${ctx.escHtml(slot.name)} — Click to locate in Skills &amp; Gems">
                  ${emblemFor(slot.name, 34)}
                  <span class="omen-rot-tile-key">${ctx.escHtml(slot.key)}</span>
                </button>
                <span class="omen-rot-name" style="font-size:10px;color:var(--text-2);font-weight:600;max-width:76px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;text-align:center;" title="${ctx.escHtml(slot.name)}">${ctx.escHtml(slot.shortName)}</span>
              </div>`;
            }).join("")}
          </div>
          <div class="omen-rot-caption" title="${ctx.escHtml(pickRot.map(s => s.name).join(" → "))}">${ctx.escHtml(rotCaption)}</div>
        </div>
      `;

      const primaryCta = document.getElementById("skillsRailPrimaryCta");
      if (primaryCta) {
        primaryCta.onclick = () => {
          if (hasTargetDiffPending && typeof syncAllTargetLinks === "function") {
            syncAllTargetLinks();
          } else if (canSwapEleToEff) {
            swapEleArmamentToEfficiency(effTier);
          } else {
            ctx.pollPobCharacterSheet(true);
            ctx.showToast("Refreshed active skill gems with embedded PoB2!");
          }
        };
      }
      rail.querySelectorAll("[data-rec-act]").forEach(card => {
        const runAct = () => {
          const act = card.dataset.recAct;
          if (act === "mana_fix") swapEleArmamentToEfficiency(effTier);
          else if (act === "filter_buffs") { skillsViewFilter = "buffs"; renderPobSkillsManager(true); }
          else if (act === "open_spirit_sim") { skillsRailTab = "spirit"; skillsViewFilter = "buffs"; renderPobSkillsManager(true); }
          else if (act === "focus_active") { skillsViewFilter = "active"; renderPobSkillsManager(true); }
          else if (act === "focus_all") { skillsViewFilter = "all"; renderPobSkillsManager(true); }
          else if (act === "jump_missing_skills") {
            const el = document.getElementById("missingTargetSkillsSection");
            if (el) el.scrollIntoView({ behavior: "smooth", block: "start" });
          }
          else if (act === "jump_first_mismatch" && targetDiffSummary && targetDiffSummary.firstMismatchGi >= 0) {
            if (typeof onSelectSkillRow === "function") onSelectSkillRow(targetDiffSummary.firstMismatchGi);
          }
          else if (act === "jump_first_off_target" && targetDiffSummary && targetDiffSummary.firstOffTargetGi >= 0) {
            if (typeof onSelectSkillRow === "function") onSelectSkillRow(targetDiffSummary.firstOffTargetGi);
          }
          else if (act === "add_clarity" && clarityTarget && clarityTarget.idx >= 0 && pobSkillsDraft[clarityTarget.idx]) {
            const cname = spFree >= 20 ? "Clarity II" : "Clarity I";
            const targetGrp = pobSkillsDraft[clarityTarget.idx];
            if (!targetGrp.gems.some(gm => /\bclarity\b/i.test(gm.name || ""))) {
              targetGrp.gems.push({ name: cname, level: 1, quality: 0, enabled: true, count: 1 });
              postPobSkills({ skills: pobSkillsDraft }, `Linked ${cname} → ${clarityTarget.buffName || "Spirit buff"}`);
            }
          }
        };
        card.onclick = runAct;
        card.onkeydown = (ev) => { if (ev.key === "Enter" || ev.key === " ") { ev.preventDefault(); runAct(); } };
      });
      rail.querySelectorAll(".sk-rail-sp-toggle").forEach(chk => {
        chk.onchange = () => {
          const gi = Number(chk.dataset.gi);
          if (!pobSkillsDraft[gi]) return;
          pobSkillsDraft[gi].enabled = chk.checked;
          if (typeof applyDraftNow === "function") {
            applyDraftNow(`${chk.checked ? "Enabled" : "Disabled"} ${(pobSkillsDraft[gi].gems && pobSkillsDraft[gi].gems[0] && pobSkillsDraft[gi].gems[0].name) || "Spirit Buff"}`);
          } else {
            postPobSkills({ skills: pobSkillsDraft }, "Toggled Spirit buff");
          }
        };
      });
      rail.querySelectorAll("[data-rot-gi]").forEach(btn => {
        btn.onclick = () => {
          const gi = Number(btn.dataset.rotGi);
          if (typeof onSelectSkillRow === "function" && Number.isInteger(gi)) onSelectSkillRow(gi);
        };
      });
    }

    // =========================================================================
    // TAB ENTRY POINT: SKILLS, ROADMAP, COMBAT PLAYBOOK & CRAFTING NOTES
    // =========================================================================
    function renderSkillsAndZone() {
      const arcMerc = isArcGuideSkillsActive();
      const customGuide = ctx.isCustomGuidePackActive();
      const hasGuidePlaybook = arcMerc || customGuide;
      const refBar = document.getElementById("nonMercSkillsRefBar");
      const mercRoadmapCard = document.getElementById("mercenaryRoadmapCard");
      const playbookCard = document.getElementById("combatPlaybookCard");
      const lvl = Number((ctx.pobSheet && ctx.pobSheet.level) || ctx.state.level || 1);
      const guidePack = ctx.activeGuidePack;
      const packStage = guidePack && Array.isArray(guidePack.stages) && guidePack.stages.length
        ? (guidePack.stages.find(s => lvl >= (s.minLevel || 1) && lvl <= (s.maxLevel || 100)) || guidePack.stages[guidePack.stages.length - 1])
        : null;
      const hasPackPlaybookSteps = Boolean(packStage && ((packStage.clearingSteps && packStage.clearingSteps.length) || (packStage.bossingSteps && packStage.bossingSteps.length)));
      const roadmap = ctx.LEVEL_UPGRADE_ROADMAP;
      const showRoadmap = hasGuidePlaybook && Array.isArray(roadmap) && roadmap.length > 0;
      const showPlaybook = arcMerc || (customGuide && hasPackPlaybookSteps);

      if (!hasGuidePlaybook) {
        const hasChar = ctx.hasLoadedCharacter();
        const clsLbl = ctx.getActiveClassLabel();
        const hasTgt = ctx.hasCustomTargetBuild();
        if (refBar) {
          if (hasTgt || !hasChar) {
            refBar.style.display = "none";
          } else {
            refBar.style.display = "block";
            refBar.innerHTML = `<div class="subbox" style="display:flex;align-items:center;justify-content:space-between;gap:10px;flex-wrap:wrap;margin-bottom:10px;border-color:var(--border-brass);">
              <div style="font-size:12px;"><b style="color:var(--gold-bright);">${ctx.escHtml(clsLbl)}</b> active — showing your live Path of Building 2 G-Menu below (set a Target Build on the Passive Tree or load a <code>.guide.json</code> to see gem &amp; support swaps).</div>
            </div>`;
          }
        }
      } else {
        if (refBar) refBar.style.display = "none";
      }
      if (mercRoadmapCard) mercRoadmapCard.style.display = showRoadmap ? "block" : "none";
      if (playbookCard) playbookCard.style.display = showPlaybook ? "block" : "none";

      renderLevelUpgradeRoadmap();
      renderPobSkillsManager();
      const stages = Array.isArray(ctx.STAGES) ? ctx.STAGES : [];
      const st = stages.find(s => lvl >= s.min && lvl <= s.max) || stages[stages.length - 1] || null;
      const actBadgeEl = document.getElementById("actBadge");
      if (actBadgeEl) actBadgeEl.textContent = st ? st.act : ctx.detectCurrentActKey();

      // Render honest Combat Playbook (hydrated dynamically from activeGuidePack if present, NEVER falling through to ARC on non-ARC builds!)
      const pbEl = document.getElementById("combatPlaybookBody");
      const jwEl = document.getElementById("jewellerOrderStrip");
      const pbStyleEl = document.getElementById("combatPlaybookStyle");
      if (pbStyleEl) {
        pbStyleEl.textContent = guidePack
          ? `${guidePack.name} (${ctx.getActiveClassLabel()})`
          : (arcMerc ? "WASD + Galvanic Overdrive Crossbow (ARC Overdrive v2.2)" : ctx.getActiveClassLabel());
      }
      if (pbEl && showPlaybook) {
        if (hasPackPlaybookSteps) {
          const cSteps = (packStage.clearingSteps || []).map(s => ctx.formatSafeGuideText(s));
          const bSteps = (packStage.bossingSteps || []).map(s => ctx.formatSafeGuideText(s));
          pbEl.innerHTML = `
            <div class="playbook-box">
              <div class="playbook-hdr"><b style="color:var(--blue);">Clearing Packs</b><span class="pill pill-blue pill-xs">${ctx.escHtml(packStage.actLabel || "Clear")}</span></div>
              <div class="playbook-steps">
                ${cSteps.map((s, idx) => `<div class="playbook-step"><span class="playbook-num">${idx + 1}</span><div>${s}</div></div>`).join("") || `<div class="dim">No clearing steps specified.</div>`}
              </div>
            </div>
            <div class="playbook-box">
              <div class="playbook-hdr"><b style="color:var(--red);">Bosses &amp; Tanky Rares</b><span class="pill pill-red pill-xs">Boss Rotation</span></div>
              <div class="playbook-steps">
                ${bSteps.map((s, idx) => `<div class="playbook-step"><span class="playbook-num boss">${idx + 1}</span><div>${s}</div></div>`).join("") || `<div class="dim">No bossing steps specified.</div>`}
              </div>
            </div>
          `;
          if (jwEl) jwEl.innerHTML = packStage.jewellerAndSpiritNote ? ctx.formatSafeGuideText(packStage.jewellerAndSpiritNote) : "";
          ctx.renderCraftingNotesPane();
          return;
        }
        if (!arcMerc) {
          ctx.renderCraftingNotesPane();
          return;
        }
        let clearSteps = [], bossSteps = [], jwNote = "";
        if (lvl < 14) {
          clearSteps = [
            "<b>Right-Click — Permafrost Bolts:</b> Freeze packs safely as you move.",
            "<b>Q — Fragmentation Rounds:</b> Shatter frozen packs &amp; tough rares."
          ];
          bossSteps = [
            "<b>Drop Frost Bomb</b> under the boss to strip Cold Resistance.",
            "<b>Freeze with Permafrost Bolts</b> → blast with <b>Fragmentation Rounds</b>."
          ];
          jwNote = "<b>Save a Level 5+ Uncut Skill Gem</b> for <b>Galvanic Rounds</b> (RMB · Main Clear!) at Level 14!";
        } else if (lvl < 31) {
          clearSteps = [
            "<b>Hold Right-Click — Galvanic Rounds + WASD:</b> Rapid-fire chaining lightning beams (+400% MORE Shock)! Link Rapid Attacks I + Elemental Armament I (or Efficiency I if OOM) + Fresh Clip (Lv 20+).",
            "<b>Toss Q — Voltaic Grenade (Lv 22+):</b> Zero ammo-swap Electrocute blast on tough rares &amp; bosses.",
            "<b>Stop using</b> Permafrost Bolts, Fragmentation Rounds &amp; Frost Bomb."
          ];
          bossSteps = [
            "<b>Cast W — Voltaic Mark (Lv 22+):</b> Boosts Electrocute buildup &amp; grants <b>+30% Gain as Extra Lightning</b> for 10s + +8% Phys Mana Leech!",
            "<b>Toss Q — Voltaic Grenade</b> (zero ammo-swap!) to Electrocuted-freeze the boss &amp; activate Voltaic Mark.",
            "<b>Hold Right-Click — Galvanic Rounds</b> while strafing boss slams."
          ];
          jwNote = "<b>Upgrade &amp; Jeweller's Order:</b> 1st 4-Link → <b>Galvanic Rounds</b> (#1) · Spirit (30/30) → <b>Herald of Thunder + Lightning Attunement</b> · Keep <b>GREEN supports</b> highest for Gem Studded!";
        } else if (lvl < 65) {
          clearSteps = [
            "<b>Hold Right-Click — Galvanic Rounds + WASD (Set I):</b> Human Rhoa sprint-clear (Rapid Attacks + Elemental Armament II / Efficiency II + Fresh/Rapid Clip + Mobility + Fork!).",
            "<b>Toss Q — Voltaic Grenade:</b> 0.5s Electrocute + -26% Lightning Exposure + Grounding Rod Lightning Burst on tough rares!"
          ];
          bossSteps = [
            "<b>Cast W — Voltaic Mark</b> (+30% Extra Lightning + +8% Phys Mana Leech!).",
            "<b>Toss Q — Voltaic Grenade</b> to Electrocute &amp; apply Exposure + Jolt.",
            "<b>Tap R — Emergency Reload</b>, then <b>keep holding 5L Galvanic Rounds</b> on bosses until Shockburst Shards is <b>5L + 20% Quality + Weapon Set II</b>!"
          ];
          jwNote = "<b>Honest Lv 31–64 Order:</b> 5L <b>Galvanic Rounds</b> out-DPSes 3L–4L Shockburst during campaign! Put your <b>1st 20% Quality</b> into <b>Shockburst Shards</b> (+2 fragments). At <b>100 Campaign Spirit</b> run Herald (30) + Wind Dancer (30, Pin + Surprise Attack 0 Sp!) + Clarity II (+20) + Cannibalism I (+15) = 95/100 Sp!";
        } else {
          clearSteps = [
            "<b>Hold Right-Click — Galvanic Rounds + WASD (Set I):</b> Sprint-clearing chain-beam shotgun! (Rapid Attacks II + Elemental Armament II / Efficiency II + Rapid Clip + Mobility + Fork!)",
            "<b>Toss Q — Voltaic Grenade on tanky rares:</b> 0.5s Electrocute + -26% Exposure + Grounding Rod (Galvanic Chaining Beams trigger 20-radius Lightning Burst AoE!)."
          ];
          bossSteps = [
            "<b>Cast W — Voltaic Mark</b> (+30–43% Extra Lightning at 20–24%Q w/ Trial 4 Advanced Thaumaturgy!).",
            "<b>Toss Q — Voltaic Grenade</b> (0.5s Electrocute + -26% Exposure + Jolt + Grounding Rod!) + <b>1 tap Galvanic (RMB)</b> for Shock &amp; Lightning Burst.",
            "<b>Tap R — Emergency Reload</b> + Life Flask, then <b>Hold E — 5L+ 20%Q Shockburst Shards (Set II)</b> point-blank (&lt;1.5m so all 10 frags + Pulse hit)!"
          ];
          jwNote = "<b>Endgame Quality &amp; 10R=10G=10B Order:</b> <b>#1 Shockburst Shards (20%Q FIRST = +2 fragments!)</b> · <b>#2 Voltaic Mark</b> · <b>#3 Galvanic Rounds (+4 bolts + Trial 4 +30–39% Shock Mag!)</b> · Spirit: 95/100 (Herald+Wind+Clarity II+Cannibalism I) until 120+ Sp Overdrive!";
        }
        pbEl.innerHTML = `
          <div class="playbook-box">
            <div class="playbook-hdr"><b style="color:var(--blue);">Clearing Packs (95% of Gameplay)</b><span class="pill pill-blue pill-xs">Hold + Strafe</span></div>
            <div class="playbook-steps">
              ${clearSteps.map((s, idx) => `<div class="playbook-step"><span class="playbook-num">${idx + 1}</span><div>${s}</div></div>`).join("")}
            </div>
          </div>
          <div class="playbook-box">
            <div class="playbook-hdr"><b style="color:var(--red);">Bosses &amp; Tanky Rares</b><span class="pill pill-red pill-xs">${lvl >= 65 ? "Point-Blank Burst" : "5L Galvanic Bossing"}</span></div>
            <div class="playbook-steps">
              ${bossSteps.map((s, idx) => `<div class="playbook-step"><span class="playbook-num boss">${idx + 1}</span><div>${s}</div></div>`).join("")}
            </div>
          </div>
        `;
        if (jwEl) jwEl.innerHTML = jwNote;
      }

      ctx.renderCraftingNotesPane();
    }

    // =========================================================================
    // STATIC DOM EVENT WIRING (CALLED ONCE DURING APP INIT)
    // =========================================================================
    function bindEvents() {
      // Wire Tab 3 G-Menu Search Bar
      const skSearchInp = document.getElementById("skillsSearchInput");
      const skSearchClr = document.getElementById("skillsSearchClear");
      const skSearchKbd = document.getElementById("skillsSearchKbd");
      if (skSearchInp) {
        const syncSkSearchUi = () => {
          skillsSearchQuery = skSearchInp.value.trim();
          const hasVal = skillsSearchQuery.length > 0;
          if (skSearchClr) skSearchClr.style.display = hasVal ? "inline-block" : "none";
          if (skSearchKbd) skSearchKbd.style.display = hasVal ? "none" : "inline-block";
          renderPobSkillsManager(true);
        };
        skSearchInp.addEventListener("input", syncSkSearchUi);
        if (skSearchClr) {
          skSearchClr.onclick = () => {
            skSearchInp.value = "";
            syncSkSearchUi();
            skSearchInp.focus();
          };
        }
      }

      const upFilterGrp = document.getElementById("upgradeFilterGroup");
      if (upFilterGrp) {
        upFilterGrp.querySelectorAll("[data-upfilter]").forEach(b => {
          b.onclick = () => {
            ctx.state.upgradeFilter = b.dataset.upfilter;
            ctx.saveState();
            renderLevelUpgradeRoadmap();
          };
        });
      }

      const tickPastUpBtn = document.getElementById("tickPastUpgradesBtn");
      if (tickPastUpBtn) {
        tickPastUpBtn.onclick = () => {
          const lvl = ctx.state.level || 1;
          const roadmap = Array.isArray(ctx.LEVEL_UPGRADE_ROADMAP) ? ctx.LEVEL_UPGRADE_ROADMAP : [];
          for (const tier of roadmap) {
            if (tier.maxLvl < lvl) {
              for (const it of tier.items) ctx.state.checkedUpgrades[it.id] = true;
            }
          }
          ctx.saveState();
          renderLevelUpgradeRoadmap();
          ctx.renderOverview();
          ctx.showToast("Marked earlier level upgrades done!");
        };
      }
    }

    return {
      bindEvents,
      getPobSkillsDraft: () => pobSkillsDraft,
      isPobSkillsCustomActive: () => pobSkillsCustomActive,
      isPobSkillsDirty: () => pobSkillsDirty,
      setPobSkillsDirty: (v) => { pobSkillsDirty = !!v; },
      fetchPobGemCatalog,
      lookupGemMeta,
      gemColorOrbClass,
      fetchPobSkills,
      postPobSkills,
      getEquippedGemNameSet,
      isRoadmapItemAutoDone,
      findPrimaryClearSkillGroupIndex,
      swapEleArmamentToEfficiency,
      computeTargetGemsOverviewStats,
      renderPobSkillsManager,
      renderSkillsAndZone,
      handleEscapeSearch: () => {
        const sInp = document.getElementById("skillsSearchInput");
        if (document.activeElement === sInp || skillsSearchQuery) {
          skillsSearchQuery = "";
          if (sInp) { sInp.value = ""; sInp.blur(); }
          const sClr = document.getElementById("skillsSearchClear");
          if (sClr) {
            sClr.classList.remove("show");
            sClr.style.display = "none";
          }
          const sKbd = document.getElementById("skillsSearchKbd");
          if (sKbd) sKbd.style.display = "inline-block";
          renderPobSkillsManager(true);
          return true;
        }
        return false;
      },
    };
  };
})();
