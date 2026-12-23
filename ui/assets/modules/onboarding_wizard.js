/* ==========================================================================
   Omen — 30-Second First-Run Onboarding Wizard (3-Step Obsidian & Gold Card)
   Re-openable anytime from Sync Center ("Quick Setup") · Zero Emojis
   ========================================================================== */
(() => {
  "use strict";
  window.OmenModules = window.OmenModules || {};

  const TEN_CLASSES = [
    { name: "Ranger", sub: "Bow · Dex" },
    { name: "Huntress", sub: "Spear · Dex" },
    { name: "Warrior", sub: "Slam · Str" },
    { name: "Duelist", sub: "Martial · Str/Dex" },
    { name: "Mercenary", sub: "Crossbow · Str/Dex" },
    { name: "Druid", sub: "Primal · Str/Int" },
    { name: "Witch", sub: "Minion / Occult · Int" },
    { name: "Sorceress", sub: "Elemental · Int" },
    { name: "Shadow", sub: "Crit / Trap · Dex/Int" },
    { name: "Monk", sub: "Quarterstaff · Dex/Int" }
  ];

  const ASC_CLASS_MAP = {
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

  function detectBaseClassName(rawLabel) {
    const s = String(rawLabel || "").trim().toLowerCase();
    if (!s || s === "all classes") return "";
    const direct = TEN_CLASSES.find(c => c.name.toLowerCase() === s);
    if (direct) return direct.name;
    if (ASC_CLASS_MAP[s]) return ASC_CLASS_MAP[s];
    for (const [k, v] of Object.entries(ASC_CLASS_MAP)) {
      if (s.includes(k)) return v;
    }
    for (const c of TEN_CLASSES) {
      if (s.includes(c.name.toLowerCase())) return c.name;
    }
    return "";
  }

  window.OmenModules.createOnboardingWizard = function createOnboardingWizard(ctx) {
    let currentStep = 1; // 1 | 2 | 3
    let selectedClass = "";
    let userPickedClass = false;
    let forceOpen = false;
    let inlinePobDraft = "";
    let importBusy = false;
    let lastRenderSig = "";

    function shouldShow({ equippedCount = 0, hasPobImport = false } = {}) {
      if (forceOpen) return true;
      return Boolean(!ctx.state.onboardingDismissed && equippedCount === 0 && !hasPobImport);
    }

    function reopen() {
      forceOpen = true;
      currentStep = 1;
      lastRenderSig = "";
      ctx.state.onboardingDismissed = false;
      ctx.saveState();
      if (ctx.syncCenterOpen && typeof ctx.openSyncCenter === "function") {
        ctx.openSyncCenter(false);
      }
      if (ctx.state.activeTab !== "overview" && typeof ctx.setTab === "function") {
        ctx.setTab("overview");
      } else if (typeof ctx.renderOverview === "function") {
        ctx.renderOverview();
      }
      setTimeout(() => {
        const el = document.getElementById("onboardingStrip");
        if (el) el.scrollIntoView({ behavior: "smooth", block: "start" });
      }, 30);
    }

    function dismiss(showReadyToast = false) {
      forceOpen = false;
      lastRenderSig = "";
      ctx.state.onboardingDismissed = true;
      ctx.saveState();
      if (typeof ctx.renderOverview === "function") ctx.renderOverview();
      if (showReadyToast && typeof ctx.showToast === "function") {
        ctx.showToast("Setup complete — press Ctrl+D in PoE 2 anytime!");
      }
    }

    function render(el, { equippedCount = 0, hasPobImport = false } = {}) {
      if (!el) return;
      if (!shouldShow({ equippedCount, hasPobImport })) {
        el.style.display = "none";
        el.classList.remove("onboarding-wizard");
        lastRenderSig = "";
        return;
      }

      const logOk = Boolean(ctx.liveStatusInfo && ctx.liveStatusInfo.clientLogFound);
      const pobOk = Boolean(ctx.pobEngineStatus && ctx.pobEngineStatus.ready);
      const rawDetected = (ctx.liveServerState && ctx.liveServerState.character && ctx.liveServerState.character.class)
        || (ctx.pobImportState && (ctx.pobImportState.ascendClassName || ctx.pobImportState.className))
        || "";
      const detectedClass = detectBaseClassName(rawDetected);
      if (!userPickedClass) {
        if (detectedClass) {
          selectedClass = detectedClass;
        } else if (!selectedClass && ctx.state && ctx.state.onboardingClass) {
          selectedClass = detectBaseClassName(ctx.state.onboardingClass) || String(ctx.state.onboardingClass).trim();
        }
      }
      const effClass = selectedClass || detectedClass || "";

      const sig = [
        currentStep,
        effClass,
        detectedClass,
        logOk ? 1 : 0,
        pobOk ? 1 : 0,
        importBusy ? 1 : 0
      ].join("|");

      el.style.display = "block";
      el.classList.add("onboarding-wizard");

      // Avoid clobbering focused inline input during background live polls
      if (sig === lastRenderSig && el.innerHTML.trim().length > 0) {
        return;
      }
      if (currentStep === 2 && !importBusy && document.activeElement && document.activeElement.id === "onbInlinePobInput" && el.innerHTML.trim().length > 0) {
        return;
      }
      lastRenderSig = sig;

      const stepLabels = [
        { num: 1, label: "Class & Link" },
        { num: 2, label: "Pick Your Path" },
        { num: 3, label: "Hotkeys & Ready" }
      ];

      const stepperHtml = `
        <div class="onb-steps" role="tablist" aria-label="Onboarding Steps">
          ${stepLabels.map(st => {
            const isAct = currentStep === st.num;
            const isDone = currentStep > st.num;
            return `<button type="button" class="onb-step-pill${isAct ? " is-active" : ""}${isDone ? " is-done" : ""}" role="tab" aria-selected="${isAct ? "true" : "false"}" data-onb-step="${st.num}">
              <span class="onb-step-num num">${isDone ? ctx.ico("check") : st.num}</span>
              <span>${ctx.escHtml(st.label)}</span>
            </button>`;
          }).join("")}
        </div>
      `;

      let stepBodyHtml = "";
      if (currentStep === 1) {
        stepBodyHtml = `
          <div class="onb-link-row">
            <div class="onb-link-pills">
              ${logOk
                ? `<span class="pill pill-green pill-xs">${ctx.ico("check")} Client.txt Live</span>`
                : `<button id="onbLocateLogBtn" type="button" class="pill pill-amber pill-xs onb-pill-btn" title="Locate Path of Exile 2 logs\\Client.txt">${ctx.ico("warn")} Locate Client.txt…</button>`}
              <span class="pill ${pobOk ? "pill-green" : "pill-amber"} pill-xs">${pobOk ? `${ctx.ico("check")} PoB2 Engine Ready` : `${ctx.ico("clock")} PoB2 Warming Up`}</span>
              ${detectedClass ? `<span class="pill pill-blue pill-xs">Detected: ${ctx.escHtml(detectedClass)}</span>` : ""}
            </div>
            <span class="dim" style="font-size:11px;">Pick your class to tailor starter builds &amp; regex</span>
          </div>

          <div class="onb-class-grid" role="radiogroup" aria-label="Select PoE 2 Class">
            ${TEN_CLASSES.map(c => {
              const isSel = effClass.toLowerCase() === c.name.toLowerCase();
              const isDet = detectedClass && detectedClass.toLowerCase() === c.name.toLowerCase();
              return `<button type="button" class="onb-class-chip${isSel ? " is-selected" : ""}${isDet ? " is-detected" : ""}" role="radio" aria-checked="${isSel ? "true" : "false"}" data-onb-cls="${ctx.escHtml(c.name)}">
                <span class="onb-class-name">${ctx.escHtml(c.name)}</span>
                <span class="onb-class-sub">${ctx.escHtml(c.sub)}</span>
              </button>`;
            }).join("")}
          </div>

          <div class="onb-footer">
            <span class="dim" style="font-size:11px;">100% GGG ToS-safe · Zero memory reading · Zero automation</span>
            <button id="onbStep1NextBtn" type="button" class="btn btn-sm btn-brass">Next: Pick Your Path →</button>
          </div>
        `;
      } else if (currentStep === 2) {
        const clsTag = effClass || "10-Class";
        stepBodyHtml = `
          <div class="onb-path-grid">
            <div class="onb-path-card is-primary">
              <div class="onb-path-kicker">Recommended</div>
              <div class="onb-path-title">Browse Starter Builds</div>
              <div class="onb-path-desc">Explore PoB2-verified PoE 2 1.0 builds${effClass ? ` pre-filtered for <b>${ctx.escHtml(effClass)}</b>` : " across all 10 classes"} with Leveling, Maps &amp; Endgame stages.</div>
              <div class="onb-path-actions">
                <button id="onbBrowseStartersBtn" type="button" class="btn btn-sm btn-gold-cta" style="width:100%;justify-content:center;">Browse ${ctx.escHtml(clsTag)} Starters</button>
              </div>
            </div>

            <div class="onb-path-card">
              <div class="onb-path-kicker">Existing Character</div>
              <div class="onb-path-title">Import My Character</div>
              <div class="onb-inline-import">
                <input id="onbInlinePobInput" type="text" class="onb-pob-input" value="${ctx.escHtml(inlinePobDraft)}" placeholder="Paste pobb.in, PoB2 code, or GGG JSON…" autocomplete="off" spellcheck="false" ${importBusy ? "disabled" : ""} />
                <button id="onbInlineImportBtn" type="button" class="btn btn-sm btn-brass" ${importBusy ? "disabled" : ""}>${importBusy ? "…" : "Import"}</button>
              </div>
              <div class="onb-path-actions">
                <button id="onbAutoWatchBtn" type="button" class="btn btn-sm btn-ghost">Auto-Watch PoB2</button>
                <button id="onbSweepShortcutBtn" type="button" class="btn btn-sm btn-green">F6 Gear Sweep</button>
              </div>
            </div>

            <div class="onb-path-card">
              <div class="onb-path-kicker">No Plan Needed</div>
              <div class="onb-path-title">Freeform Companion</div>
              <div class="onb-path-desc">Skip build plans and jump straight into <b>Ctrl+D</b> Price Check, Craft Lab, Buy-vs-Craft &amp; Waystone safety scoring.</div>
              <div class="onb-path-actions">
                <button id="onbFreeformBtn" type="button" class="btn btn-sm" style="width:100%;justify-content:center;">Continue Freeform</button>
              </div>
            </div>
          </div>

          <div class="onb-footer">
            <button id="onbStep2BackBtn" type="button" class="btn btn-sm btn-ghost">← Back</button>
            <button id="onbStep2NextBtn" type="button" class="btn btn-sm btn-ghost">Next: 3 Core Hotkeys →</button>
          </div>
        `;
      } else {
        stepBodyHtml = `
          <div class="onb-hotkey-strip">
            <div class="onb-hotkey-pill">
              <kbd class="kbd-key">Ctrl+D</kbd>
              <div class="onb-hotkey-copy">
                <b>Compare / Exact Price / Buy-vs-Craft</b>
                <span>Hover any item, gem, or waystone in PoE 2 for instant DPS delta &amp; market fair value</span>
              </div>
            </div>
            <div class="onb-hotkey-pill">
              <kbd class="kbd-key">F6</kbd>
              <div class="onb-hotkey-copy">
                <b>In-Game Gear Sweep</b>
                <span>Hover equipped gear &amp; press Ctrl+C to sync your paperdoll &amp; PoB2 sheet live</span>
              </div>
            </div>
            <div class="onb-hotkey-pill">
              <kbd class="kbd-key">F9</kbd>
              <div class="onb-hotkey-copy">
                <b>Optional HUD</b>
                <span>Cycle the minimal on-screen PoE 2 HUD (Expanded / Mini / Hidden · F11 to drag)</span>
              </div>
            </div>
          </div>

          <div class="onb-footer">
            <button id="onbStep3BackBtn" type="button" class="btn btn-sm btn-ghost">← Back</button>
            <div style="display:flex;gap:6px;align-items:center;">
              <button id="onbStep3StartersBtn" type="button" class="btn btn-sm btn-ghost">Browse Starters</button>
              <button id="onbFinishSetupBtn" type="button" class="btn btn-sm btn-gold-cta">Finish Setup</button>
            </div>
          </div>
        `;
      }

      el.innerHTML = `
        <div class="onb-wizard-hdr">
          <div class="onb-wizard-title-group">
            <span class="onb-wizard-title">Quick Setup</span>
            <span class="dim" style="font-size:11px;">30-Second PoE 2 1.0 Companion Setup</span>
          </div>
          <div class="onb-wizard-hdr-right">
            ${stepperHtml}
            <button id="onbDismissBtn" type="button" class="btn btn-sm btn-ghost" title="Dismiss quick setup (re-open anytime from Import / Sync)">Dismiss</button>
          </div>
        </div>
        <div class="onb-wizard-body">
          ${stepBodyHtml}
        </div>
      `;

      // Wire shared header controls
      el.querySelectorAll("[data-onb-step]").forEach(btn => {
        btn.onclick = () => {
          const next = Number(btn.dataset.onbStep);
          if (next >= 1 && next <= 3 && next !== currentStep) {
            currentStep = next;
            lastRenderSig = "";
            render(el, { equippedCount, hasPobImport });
          }
        };
      });
      const dismissBtn = document.getElementById("onbDismissBtn");
      if (dismissBtn) dismissBtn.onclick = () => dismiss(false);

      // Step 1 events
      const locLogBtn = document.getElementById("onbLocateLogBtn");
      if (locLogBtn) {
        locLogBtn.onclick = () => {
          const picker = document.getElementById("syncPickClientLogBtn") || document.getElementById("pickClientLogBtn");
          if (picker) picker.click();
          else if (typeof ctx.openSyncCenter === "function") ctx.openSyncCenter(true, false);
        };
      }
      el.querySelectorAll("[data-onb-cls]").forEach(btn => {
        btn.onclick = () => {
          selectedClass = btn.dataset.onbCls || "";
          userPickedClass = true;
          ctx.state.onboardingClass = selectedClass;
          ctx.saveState();
          if (typeof ctx.updateBrandProfileBadge === "function") ctx.updateBrandProfileBadge();
          if (typeof ctx.renderDynamicClassRegex === "function") ctx.renderDynamicClassRegex();
          lastRenderSig = "";
          render(el, { equippedCount, hasPobImport });
        };
      });
      const s1Next = document.getElementById("onbStep1NextBtn");
      if (s1Next) {
        s1Next.onclick = () => {
          currentStep = 2;
          lastRenderSig = "";
          render(el, { equippedCount, hasPobImport });
        };
      }

      // Step 2 events
      const browseBtn = document.getElementById("onbBrowseStartersBtn");
      if (browseBtn) {
        browseBtn.onclick = () => {
          if (typeof ctx.openStarterBrowser === "function") {
            ctx.openStarterBrowser({ className: effClass || "All" });
          }
        };
      }
      const pobInp = document.getElementById("onbInlinePobInput");
      const pobImpBtn = document.getElementById("onbInlineImportBtn");
      const runInlineImport = async () => {
        const val = (pobInp ? pobInp.value : inlinePobDraft).trim();
        if (!val) {
          if (typeof ctx.showToast === "function") {
            ctx.showToast("Paste a PoB2 link, share code, or GGG JSON first.");
          }
          if (pobInp) pobInp.focus();
          return;
        }
        if (importBusy || typeof ctx.importBuildPayload !== "function") return;
        if (pobInp && typeof pobInp.blur === "function") pobInp.blur();
        importBusy = true;
        inlinePobDraft = val;
        lastRenderSig = "";
        render(el, { equippedCount, hasPobImport });
        try {
          const ok = await ctx.importBuildPayload(val, "character");
          if (ok) {
            inlinePobDraft = "";
            currentStep = 3;
            forceOpen = true;
          }
        } finally {
          importBusy = false;
          lastRenderSig = "";
          render(el, { equippedCount, hasPobImport });
        }
      };
      if (pobInp) {
        pobInp.oninput = () => { inlinePobDraft = pobInp.value; };
        pobInp.onkeydown = (ev) => {
          if (ev.key === "Enter") {
            ev.preventDefault();
            runInlineImport();
          }
        };
      }
      if (pobImpBtn) pobImpBtn.onclick = runInlineImport;

      const watchBtn = document.getElementById("onbAutoWatchBtn");
      if (watchBtn) {
        watchBtn.onclick = () => {
          if (typeof ctx.openSyncCenter === "function") ctx.openSyncCenter(true, false);
          setTimeout(() => {
            const wEl = document.getElementById("pobWatcherToggle");
            if (wEl) wEl.scrollIntoView({ behavior: "smooth", block: "center" });
          }, 50);
        };
      }
      const sweepBtn = document.getElementById("onbSweepShortcutBtn");
      if (sweepBtn) {
        sweepBtn.onclick = () => {
          const tb = document.getElementById("toggleScanModeBtn");
          if (tb) tb.click();
        };
      }
      const freeBtn = document.getElementById("onbFreeformBtn");
      if (freeBtn) {
        freeBtn.onclick = () => {
          if (effClass) {
            ctx.state.onboardingClass = effClass;
            ctx.saveState();
            if (typeof ctx.updateBrandProfileBadge === "function") ctx.updateBrandProfileBadge();
            if (typeof ctx.renderDynamicClassRegex === "function") ctx.renderDynamicClassRegex();
          }
          currentStep = 3;
          lastRenderSig = "";
          render(el, { equippedCount, hasPobImport });
        };
      }
      const s2Back = document.getElementById("onbStep2BackBtn");
      if (s2Back) {
        s2Back.onclick = () => {
          currentStep = 1;
          lastRenderSig = "";
          render(el, { equippedCount, hasPobImport });
        };
      }
      const s2Next = document.getElementById("onbStep2NextBtn");
      if (s2Next) {
        s2Next.onclick = () => {
          currentStep = 3;
          lastRenderSig = "";
          render(el, { equippedCount, hasPobImport });
        };
      }

      // Step 3 events
      const s3Back = document.getElementById("onbStep3BackBtn");
      if (s3Back) {
        s3Back.onclick = () => {
          currentStep = 2;
          lastRenderSig = "";
          render(el, { equippedCount, hasPobImport });
        };
      }
      const s3Starters = document.getElementById("onbStep3StartersBtn");
      if (s3Starters) {
        s3Starters.onclick = () => {
          if (typeof ctx.openStarterBrowser === "function") {
            ctx.openStarterBrowser({ className: effClass || "All" });
          }
        };
      }
      const finishBtn = document.getElementById("onbFinishSetupBtn");
      if (finishBtn) {
        finishBtn.onclick = () => {
          if (effClass) {
            ctx.state.onboardingClass = effClass;
            ctx.saveState();
            if (typeof ctx.updateBrandProfileBadge === "function") ctx.updateBrandProfileBadge();
            if (typeof ctx.renderDynamicClassRegex === "function") ctx.renderDynamicClassRegex();
          }
          dismiss(true);
        };
      }
    }

    return {
      render,
      reopen,
      dismiss,
      shouldShow,
      getSelectedClass: () => selectedClass
    };
  };
})();
