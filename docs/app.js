/* ==========================================================================
   OMEN v3 — Interactive Controller
   Zero scroll-event layout mutations. Offscreen canvas pause via
   IntersectionObserver. Full prefers-reduced-motion & Rule 5 UI states.
   ========================================================================== */

(() => {
  'use strict';

  const prefersReducedMotion = window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  const params = new URLSearchParams(window.location.search);

  if (params.get('all') === '1' || prefersReducedMotion) {
    document.documentElement.classList.add('show-all');
  }

  /* ------------------------------------------------------------------------
     1. STAGGERED REVEAL (IntersectionObserver only — zero scroll listeners)
     ------------------------------------------------------------------------ */
  function initReveals() {
    const nodes = document.querySelectorAll('.reveal');
    if (document.documentElement.classList.contains('show-all') || !('IntersectionObserver' in window)) {
      nodes.forEach((n) => n.classList.add('is-visible'));
      return;
    }

    const observer = new IntersectionObserver(
      (entries) => {
        entries.forEach((entry) => {
          if (entry.isIntersecting) {
            entry.target.classList.add('is-visible');
            observer.unobserve(entry.target);
          }
        });
      },
      { threshold: 0.08, rootMargin: '0px 0px -32px 0px' }
    );

    nodes.forEach((n) => observer.observe(n));
  }

  /* ------------------------------------------------------------------------
     2. MOBILE NAVIGATION DRAWER
     ------------------------------------------------------------------------ */
  function initMobileNav() {
    const toggle = document.getElementById('nav-toggle');
    const drawer = document.getElementById('mobile-nav');
    if (!toggle || !drawer) return;

    const close = () => {
      toggle.setAttribute('aria-expanded', 'false');
      drawer.hidden = true;
    };

    toggle.addEventListener('click', () => {
      const open = toggle.getAttribute('aria-expanded') === 'true';
      toggle.setAttribute('aria-expanded', String(!open));
      drawer.hidden = open;
    });

    drawer.querySelectorAll('a').forEach((link) => {
      link.addEventListener('click', close);
    });

    document.addEventListener('keydown', (e) => {
      if (e.key === 'Escape' && !drawer.hidden) {
        close();
        toggle.focus();
      }
    });
  }

  /* ------------------------------------------------------------------------
     3. HERO NATIVE TAURI V2 WINDOW TABS ([1] / [2] / [3])
     ------------------------------------------------------------------------ */
  function initHeroTabs() {
    const tabs = Array.from(document.querySelectorAll('[data-hero-tab]'));
    const screens = Array.from(document.querySelectorAll('[data-hero-screen]'));
    const statusText = document.getElementById('hero-status-text');
    const panel = document.getElementById('hpanel');
    const heroSection = document.getElementById('top');
    if (!tabs.length || !screens.length) return;

    const statusLines = [
      'CRAFT STUDIO \u00B7 1,558 BASES \u00B7 1,136 EMPIRICAL WEIGHTS (1.0.1.1) \u00B7 34 OMENS & SAGAS',
      'POB2 LIVE \u00B7 185.2K DPS \u00B7 12.0K EHP \u00B7 5/5 CHECKS CLEAN \u00B7 100/100 PTS MATCHED',
      'POB2 WORKER \u00B7 5,459-NODE 1.0.1 TREE \u00B7 WS I/II/III \u00B7 ALL 10 CLASSES & 27 ASCENDANCIES'
    ];

    function activate(idx) {
      tabs.forEach((btn, i) => {
        const active = i === idx;
        btn.classList.toggle('is-active', active);
        btn.setAttribute('aria-selected', String(active));
      });
      screens.forEach((img, i) => {
        img.classList.toggle('is-active', i === idx);
      });
      if (statusText) statusText.textContent = statusLines[idx] || statusLines[0];
      if (panel) panel.setAttribute('aria-labelledby', `htab-${idx}`);
    }

    tabs.forEach((btn, i) => {
      btn.addEventListener('click', () => activate(i));
      btn.addEventListener('keydown', (e) => {
        if (e.key === 'ArrowRight') {
          const next = (i + 1) % tabs.length;
          activate(next);
          tabs[next].focus();
        } else if (e.key === 'ArrowLeft') {
          const prev = (i - 1 + tabs.length) % tabs.length;
          activate(prev);
          tabs[prev].focus();
        }
      });
    });

    document.addEventListener('keydown', (e) => {
      if (e.ctrlKey || e.metaKey || e.altKey) return;
      const activeEl = document.activeElement;
      const tag = activeEl && activeEl.tagName;
      if (tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT' || (activeEl && activeEl.isContentEditable)) {
        return;
      }

      const idx = e.key === '1' ? 0 : e.key === '2' ? 1 : e.key === '3' ? 2 : -1;
      if (idx < 0 || !tabs[idx]) return;

      if (heroSection) {
        const rect = heroSection.getBoundingClientRect();
        const inView = rect.bottom > 80 && rect.top < window.innerHeight * 0.85;
        if (!inView) return;
      }

      activate(idx);
    });
  }

  /* ------------------------------------------------------------------------
     5. ACT III — LIVE POE 2 WORKBENCH (Craft Odds | Boss Mana | Waystone Regex)
     ------------------------------------------------------------------------ */
  function initWorkbench() {
    const tabBtns = Array.from(document.querySelectorAll('[data-wb]'));
    const panels = {
      craft: document.getElementById('wbpanel-craft'),
      mana: document.getElementById('wbpanel-mana'),
      regex: document.getElementById('wbpanel-regex')
    };

    let manaDrawRef = null;

    function selectWorkbench(mode) {
      if (!panels[mode]) mode = 'craft';
      tabBtns.forEach((btn) => {
        const active = btn.dataset.wb === mode;
        btn.classList.toggle('is-active', active);
        btn.setAttribute('aria-selected', String(active));
      });
      Object.entries(panels).forEach(([key, el]) => {
        if (!el) return;
        const active = key === mode;
        el.hidden = !active;
        el.classList.toggle('is-active', active);
      });
      if (mode === 'mana' && typeof manaDrawRef === 'function') {
        requestAnimationFrame(manaDrawRef);
      }
    }

    tabBtns.forEach((btn) => {
      btn.addEventListener('click', () => selectWorkbench(btn.dataset.wb));
    });

    /* --- MODE 1: CRAFT ODDS --- */
    initCraftOdds();

    /* --- MODE 2: BOSS MANA & SPIRIT --- */
    manaDrawRef = initManaStudio();

    /* --- MODE 3: WAYSTONE REGEX --- */
    initWaystoneRegex();

    const initialWb = params.get('wb');
    if (initialWb && panels[initialWb]) {
      selectWorkbench(initialWb);
    }
  }

  function initCraftOdds() {
    const BASE_DPS = 35240;

    const METHODS = {
      exalt: {
        label: 'Exalted Orb',
        short: 'EXALT',
        heading: 'WEIGHTED AFFIX OUTCOMES (P + S)',
        note: 'Full crossbow prefix + suffix pool \u00B7 item-level 68 weights',
        ev: '+3.40% DPS',
        hitRate: '32.2%',
        outcomes: [
          { mod: 'Adds 26\u201344 Physical Damage', slot: 'P', tier: 'T1', prob: 7.4, dpsPct: 14.8 },
          { mod: 'Hybrid % Phys + Accuracy', slot: 'P', tier: 'T2', prob: 9.6, dpsPct: 6.2 },
          { mod: '+21% increased Attack Speed', slot: 'S', tier: 'T1', prob: 8.4, dpsPct: 12.4 },
          { mod: '+3.6% to Critical Hit Chance', slot: 'S', tier: 'T1', prob: 6.8, dpsPct: 9.8 },
          { mod: 'Reduced Req. / Light Radius', slot: 'P/S', tier: 'T4', prob: 67.8, dpsPct: 0.0 }
        ]
      },
      dextral: {
        label: 'Omen of Dextral Exaltation',
        short: 'DEXTRAL',
        heading: 'WEIGHTED SUFFIX OUTCOMES (S3 LOCKED)',
        note: 'Prefix pool stripped \u00B7 Exalt locked strictly to Suffix (S3)',
        ev: '+5.18% DPS',
        hitRate: '56.6%',
        outcomes: [
          { mod: '+21% increased Attack Speed', slot: 'S', tier: 'T1', prob: 19.6, dpsPct: 12.4 },
          { mod: '+3.6% to Critical Hit Chance', slot: 'S', tier: 'T1', prob: 15.8, dpsPct: 9.8 },
          { mod: '+28% increased Projectile Speed', slot: 'S', tier: 'T2', prob: 21.2, dpsPct: 4.1 },
          { mod: '+324 to Accuracy Rating', slot: 'S', tier: 'T2', prob: 18.4, dpsPct: 1.8 },
          { mod: 'Low-Weight Utility / Reduced Req.', slot: 'S', tier: 'T4', prob: 25.0, dpsPct: 0.0 }
        ]
      },
      sinistral: {
        label: 'Omen of Sinistral Exaltation',
        short: 'SINISTRAL',
        heading: 'WEIGHTED PREFIX OUTCOMES (P3 LOCKED)',
        note: 'Suffix pool stripped \u00B7 Exalt locked strictly to Prefix (P3)',
        ev: '+5.93% DPS',
        hitRate: '63.8%',
        outcomes: [
          { mod: 'Adds 26\u201344 Physical Damage', slot: 'P', tier: 'T1', prob: 18.4, dpsPct: 14.8 },
          { mod: 'Hybrid % Phys + Accuracy', slot: 'P', tier: 'T2', prob: 23.6, dpsPct: 6.2 },
          { mod: 'Adds 19\u201334 Cold Damage', slot: 'P', tier: 'T3', prob: 21.8, dpsPct: 4.9 },
          { mod: 'Adds 21\u201338 Fire Damage', slot: 'P', tier: 'T3', prob: 16.2, dpsPct: 3.4 },
          { mod: 'Low-Tier Elemental / Stun Threshold', slot: 'P', tier: 'T4', prob: 20.0, dpsPct: 0.6 }
        ]
      }
    };

    const currencyBtns = Array.from(document.querySelectorAll('[data-currency]'));
    const oddsTable = document.getElementById('craft-odds-table');
    const outcomesLabel = document.getElementById('craft-outcomes-label');
    const methodNote = document.getElementById('craft-method-note');
    const evEl = document.getElementById('craft-ev');
    const hitRateEl = document.getElementById('craft-hitrate');
    const openCountEl = document.getElementById('craft-open-count');
    const slotStateEl = document.getElementById('craft-slot-state');
    const p3Row = document.getElementById('craft-p3-row');
    const p3Text = document.getElementById('craft-p3-text');
    const p3Badge = document.getElementById('craft-p3-badge');
    const s3Row = document.getElementById('craft-s3-row');
    const s3Text = document.getElementById('craft-s3-text');
    const s3Badge = document.getElementById('craft-s3-badge');
    const metricsBlock = document.getElementById('craft-metrics-block');
    const dpsValEl = document.getElementById('craft-dps-value');
    const dpsDeltaEl = document.getElementById('craft-dps-delta');
    const slamBtn = document.getElementById('craft-slam-btn');
    const resetBtn = document.getElementById('craft-reset-btn');
    const statusMsg = document.getElementById('craft-status-msg');
    const errBanner = document.getElementById('craft-error-banner');
    const errTitle = document.getElementById('craft-error-title');
    const errDesc = document.getElementById('craft-error-desc');
    const errSwitchBtn = document.getElementById('craft-err-switch');
    const errResetBtn = document.getElementById('craft-err-reset');
    const logEmpty = document.getElementById('craft-log-empty');
    const logList = document.getElementById('craft-roll-log');
    const clearLogBtn = document.getElementById('craft-clear-log');

    if (!oddsTable || !slamBtn || !resetBtn || !p3Row || !s3Row) return;

    const initialCraft = (params.get('craft') || '').toLowerCase();
    let currentMethod = METHODS[initialCraft] ? initialCraft : 'exalt';
    let p3Mod = null;
    let s3Mod = null;
    let isCalculating = false;
    let rollCounter = 0;
    let switchTarget = null;
    const history = [];

    // Pre-build 5 persistent outcome rows so CSS scaleX transitions animate smoothly across tabs
    const oddsRowEls = Array.from({ length: 5 }, () => {
      const rowEl = document.createElement('div');
      rowEl.className = 'odds-row';

      const modWrap = document.createElement('span');
      modWrap.className = 'odds-mod';
      const slotTag = document.createElement('span');
      slotTag.className = 'odds-slot mono';
      const modText = document.createElement('span');
      modWrap.append(slotTag, modText);

      const track = document.createElement('span');
      track.className = 'odds-track';
      track.setAttribute('aria-hidden', 'true');
      const fill = document.createElement('span');
      fill.className = 'odds-fill';
      fill.style.display = 'block';
      fill.style.transform = 'scaleX(0)';
      track.appendChild(fill);

      const probEl = document.createElement('span');
      probEl.className = 'odds-prob mono';

      const deltaEl = document.createElement('span');
      deltaEl.className = 'odds-delta mono';

      rowEl.append(modWrap, track, probEl, deltaEl);
      oddsTable.appendChild(rowEl);
      return { rowEl, slotTag, modText, fill, probEl, deltaEl };
    });

    function clearError() {
      if (errBanner) errBanner.hidden = true;
      switchTarget = null;
    }

    function showSlotError(title, desc, altMethodKey, altLabel) {
      if (!errBanner || !errTitle || !errDesc) return;
      errTitle.textContent = title;
      errDesc.textContent = desc;
      switchTarget = altMethodKey || null;
      if (errSwitchBtn) {
        if (altMethodKey && altLabel) {
          errSwitchBtn.hidden = false;
          errSwitchBtn.textContent = altLabel;
        } else {
          errSwitchBtn.hidden = true;
        }
      }
      errBanner.hidden = false;
      if (statusMsg) statusMsg.textContent = title;
    }

    function getEffectiveMethod() {
      // On Exalted Orb with only one side open, PoE 2 resolves strictly from the remaining open pool
      if (currentMethod === 'exalt') {
        if (p3Mod && !s3Mod) {
          return {
            ...METHODS.dextral,
            heading: 'WEIGHTED SUFFIX OUTCOMES (PREFIXES FULL)',
            note: 'Prefixes full (3P / 2S) \u00B7 Exalted Orb resolves strictly from suffix pool'
          };
        }
        if (!p3Mod && s3Mod) {
          return {
            ...METHODS.sinistral,
            heading: 'WEIGHTED PREFIX OUTCOMES (SUFFIXES FULL)',
            note: 'Suffixes full (2P / 3S) \u00B7 Exalted Orb resolves strictly from prefix pool'
          };
        }
      }
      return METHODS[currentMethod];
    }

    function syncSlotHighlights() {
      const pCount = 2 + (p3Mod ? 1 : 0);
      const sCount = 2 + (s3Mod ? 1 : 0);
      const openP = p3Mod ? 0 : 1;
      const openS = s3Mod ? 0 : 1;

      if (openCountEl) openCountEl.textContent = `${openP}P / ${openS}S`;

      if (slotStateEl) {
        if (openP === 1 && openS === 1) {
          slotStateEl.textContent = '2P / 2S \u00B7 1 OPEN PREFIX / 1 OPEN SUFFIX';
          slotStateEl.classList.remove('is-full');
        } else if (openP === 0 && openS === 1) {
          slotStateEl.textContent = '3P / 2S \u00B7 1 OPEN SUFFIX';
          slotStateEl.classList.remove('is-full');
        } else if (openP === 1 && openS === 0) {
          slotStateEl.textContent = '2P / 3S \u00B7 1 OPEN PREFIX';
          slotStateEl.classList.remove('is-full');
        } else {
          slotStateEl.textContent = `${pCount}P / ${sCount}S \u00B7 AFFIXES FULL`;
          slotStateEl.classList.add('is-full');
        }
      }

      // Highlight open slots targeted by the active currency method
      p3Row.classList.toggle('is-inactive-slot', !p3Mod && currentMethod === 'dextral');
      s3Row.classList.toggle('is-inactive-slot', !s3Mod && currentMethod === 'sinistral');

      resetBtn.disabled = !p3Mod && !s3Mod;
    }

    function syncCurrencyButtons() {
      currencyBtns.forEach((b) => {
        const active = b.dataset.currency === currentMethod;
        b.classList.toggle('is-active', active);
        b.setAttribute('aria-checked', String(active));
      });
    }

    function renderOdds() {
      const m = getEffectiveMethod();
      if (methodNote) methodNote.textContent = m.note;
      if (outcomesLabel) outcomesLabel.textContent = m.heading;
      if (evEl) evEl.textContent = m.ev;
      if (hitRateEl) hitRateEl.textContent = m.hitRate;

      m.outcomes.forEach((row, idx) => {
        const ui = oddsRowEls[idx];
        if (!ui) return;
        const scale = Math.max(0, Math.min(1, row.prob / 100));
        const isTop = row.dpsPct >= 9.8 && row.prob > 0;

        ui.slotTag.textContent = `[${row.slot}]`;
        ui.slotTag.classList.toggle('is-mixed', row.slot === 'P/S');
        ui.modText.textContent = row.mod;

        ui.fill.classList.toggle('is-top', isTop);
        ui.fill.style.transform = `scaleX(${scale})`;

        ui.probEl.textContent = `${row.prob.toFixed(1)}%`;
        ui.deltaEl.textContent = row.dpsPct > 0 ? `+${row.dpsPct.toFixed(1)}% DPS` : '+0.0% DPS';
        ui.deltaEl.classList.toggle('is-zero', row.dpsPct === 0);
      });

      syncSlotHighlights();
    }

    function updateDpsDisplay() {
      const pMult = p3Mod ? 1 + p3Mod.dpsPct / 100 : 1;
      const sMult = s3Mod ? 1 + s3Mod.dpsPct / 100 : 1;
      const totalMult = pMult * sMult;
      const totalPct = (totalMult - 1) * 100;
      const newDps = Math.round(BASE_DPS * totalMult);

      dpsValEl.textContent = newDps.toLocaleString('en-US');
      if (!p3Mod && !s3Mod) {
        dpsDeltaEl.textContent = 'BASE DPS';
        dpsDeltaEl.classList.remove('is-pos');
      } else {
        dpsDeltaEl.textContent = totalPct > 0 ? `+${totalPct.toFixed(1)}% DPS` : '+0.0% DPS';
        dpsDeltaEl.classList.toggle('is-pos', totalPct > 0);
      }
    }

    function renderLog() {
      if (history.length === 0) {
        logEmpty.hidden = false;
        logList.hidden = true;
        clearLogBtn.hidden = true;
        return;
      }
      logEmpty.hidden = true;
      logList.hidden = false;
      clearLogBtn.hidden = false;
      logList.innerHTML = history
        .map(
          (entry) => `
            <li>
              <div class="roll-log-top">
                <span>#${String(entry.id).padStart(2, '0')} &middot; ${entry.method} &middot; ${entry.slot}</span>
                <span class="${entry.dpsPct > 0 ? 'roll-log-pos' : ''}">+${entry.dpsPct.toFixed(1)}% DPS</span>
              </div>
              <span class="roll-log-sub">${entry.mod} (${entry.tier})</span>
            </li>
          `
        )
        .join('');
    }

    function pickOutcome(pool) {
      const r = Math.random() * 100;
      let acc = 0;
      for (const item of pool) {
        acc += item.prob;
        if (r <= acc && item.prob > 0) return item;
      }
      return pool[0];
    }

    function selectMethod(methodKey) {
      if (!METHODS[methodKey]) return;
      currentMethod = methodKey;
      clearError();
      syncCurrencyButtons();
      renderOdds();
    }

    function resetOpenSlots() {
      p3Mod = null;
      s3Mod = null;
      clearError();

      p3Row.classList.remove('is-slammed', 'is-loading');
      p3Text.textContent = '< Open Prefix >';
      p3Badge.textContent = 'OPEN';

      s3Row.classList.remove('is-slammed', 'is-loading');
      s3Text.textContent = '< Open Suffix >';
      s3Badge.textContent = 'OPEN';

      updateDpsDisplay();
      renderOdds();
      if (statusMsg) statusMsg.textContent = 'Open slots restored (2P / 2S)';
    }

    currencyBtns.forEach((btn) => {
      btn.addEventListener('click', () => {
        selectMethod(btn.dataset.currency);
      });
    });

    slamBtn.addEventListener('click', () => {
      if (isCalculating) return;

      // Validate target affix slot availability before slamming
      if (currentMethod === 'sinistral' && p3Mod) {
        if (!s3Mod) {
          showSlotError(
            'NO OPEN PREFIX',
            'Prefix slot P3 is full. Reset open slots or switch to Omen of Dextral Exaltation.',
            'dextral',
            'Switch to Omen of Dextral Exaltation'
          );
        } else {
          showSlotError(
            'NO OPEN PREFIX (3P / 3S FULL)',
            'All 6 modifier slots are filled. Reset open slots to restore 2P / 2S and slam again.'
          );
        }
        return;
      }

      if (currentMethod === 'dextral' && s3Mod) {
        if (!p3Mod) {
          showSlotError(
            'NO OPEN SUFFIX',
            'Suffix slot S3 is full. Reset open slots or switch to Omen of Sinistral Exaltation.',
            'sinistral',
            'Switch to Omen of Sinistral Exaltation'
          );
        } else {
          showSlotError(
            'NO OPEN SUFFIX (3P / 3S FULL)',
            'All 6 modifier slots are filled. Reset open slots to restore 2P / 2S and slam again.'
          );
        }
        return;
      }

      if (p3Mod && s3Mod) {
        showSlotError(
          'NO OPEN AFFIXES (3P / 3S FULL)',
          'All 6 modifier slots are filled. Reset open slots to restore 2P / 2S and slam again.'
        );
        return;
      }

      clearError();
      const effective = getEffectiveMethod();
      const hit = pickOutcome(effective.outcomes);

      // Resolve target slot ('P3' or 'S3')
      let targetSlot = 'S3';
      if (currentMethod === 'sinistral') {
        targetSlot = 'P3';
      } else if (currentMethod === 'dextral') {
        targetSlot = 'S3';
      } else {
        // Exalted Orb
        if (p3Mod && !s3Mod) {
          targetSlot = 'S3';
        } else if (!p3Mod && s3Mod) {
          targetSlot = 'P3';
        } else if (hit.slot === 'P') {
          targetSlot = 'P3';
        } else if (hit.slot === 'S') {
          targetSlot = 'S3';
        } else {
          targetSlot = Math.random() < 0.5 ? 'P3' : 'S3';
        }
      }

      const targetRow = targetSlot === 'P3' ? p3Row : s3Row;

      isCalculating = true;
      slamBtn.disabled = true;
      if (statusMsg) statusMsg.textContent = 'Recalculating PoB2...';

      // Trigger 220ms GPU skeletal shimmer (Rule 5 Loading State)
      targetRow.classList.remove('is-loading');
      metricsBlock.classList.remove('is-loading');
      void targetRow.offsetWidth;
      targetRow.classList.add('is-loading');
      metricsBlock.classList.add('is-loading');

      const delay = prefersReducedMotion ? 40 : 220;
      window.setTimeout(() => {
        targetRow.classList.remove('is-loading');
        metricsBlock.classList.remove('is-loading');

        if (targetSlot === 'P3') {
          p3Mod = hit;
          p3Row.classList.remove('is-inactive-slot');
          p3Row.classList.add('is-slammed');
          p3Text.textContent = hit.mod;
          p3Badge.textContent = hit.tier;
        } else {
          s3Mod = hit;
          s3Row.classList.remove('is-inactive-slot');
          s3Row.classList.add('is-slammed');
          s3Text.textContent = hit.mod;
          s3Badge.textContent = hit.tier;
        }

        isCalculating = false;
        slamBtn.disabled = false;

        updateDpsDisplay();
        renderOdds();
        if (statusMsg) statusMsg.textContent = `${targetSlot} rolled ${hit.tier} (${METHODS[currentMethod].short})`;

        rollCounter += 1;
        history.unshift({
          id: rollCounter,
          method: METHODS[currentMethod].short,
          slot: targetSlot,
          mod: hit.mod,
          tier: hit.tier,
          dpsPct: hit.dpsPct
        });
        if (history.length > 5) history.pop();
        renderLog();
      }, delay);
    });

    resetBtn.addEventListener('click', resetOpenSlots);
    if (errResetBtn) errResetBtn.addEventListener('click', resetOpenSlots);
    if (errSwitchBtn) {
      errSwitchBtn.addEventListener('click', () => {
        if (switchTarget) selectMethod(switchTarget);
      });
    }

    clearLogBtn.addEventListener('click', () => {
      history.length = 0;
      renderLog();
    });

    syncCurrencyButtons();
    renderOdds();
    renderLog();
  }

  /* ------------------------------------------------------------------------
     MODE 2: BOSS MANA & SPIRIT (Analytical Canvas + Spirit Overflow Error)
     ------------------------------------------------------------------------ */
  function initManaStudio() {
    const canvas = document.getElementById('mana-canvas');
    const toggleBtns = Array.from(document.querySelectorAll('[data-mana-mod]'));
    const playToggle = document.getElementById('mana-play-toggle');
    const oomBadge = document.getElementById('mana-oom-badge');
    const netValEl = document.getElementById('mana-net-value');
    const stateLabelEl = document.getElementById('mana-state-label');
    const burnValEl = document.getElementById('mana-burn-val');
    const recovValEl = document.getElementById('mana-recov-val');
    const oomValEl = document.getElementById('mana-oom-val');
    const spiritReadout = document.getElementById('spirit-readout');
    const spiritFill = document.getElementById('spirit-meter-fill');
    const spiritErrBanner = document.getElementById('spirit-error-banner');
    const spiritErrTitle = document.getElementById('spirit-error-title');
    const spiritWindRow = document.getElementById('spirit-wind-row');
    const spiritClarityRow = document.getElementById('spirit-clarity-row');
    const resolveWindBtn = document.getElementById('resolve-wind-dancer');
    const resolveClarityBtn = document.getElementById('resolve-drop-clarity');
    const restoreWindBtn = document.getElementById('restore-wind-dancer');

    if (!canvas) return null;
    const ctx = canvas.getContext('2d');
    if (!ctx) return null;

    const BASE_BURN = 93;
    const BASE_RECOV = 30;
    const MANA_POOL = 265;
    const SPIRIT_CAP = 60;

    const state = {
      efficiency: false,
      clarity: params.get('spirit_err') === '1',
      leech: false,
      inspiration: false,
      windDancer: true
    };

    let isLive = !prefersReducedMotion;
    let isVisible = false;
    let cursorSec = 4.2;
    let rafId = null;
    let lastTs = 0;

    if (playToggle && prefersReducedMotion) {
      playToggle.textContent = 'Static';
      playToggle.setAttribute('aria-pressed', 'false');
    }

    function compute() {
      const burn = Math.max(
        12,
        BASE_BURN - (state.efficiency ? 44 : 0) - (state.inspiration ? 32 : 0)
      );
      const recov =
        BASE_RECOV + (state.clarity ? 18 : 0) + (state.leech ? 26 : 0);
      const net = recov - burn;
      const oomSec = net < 0 ? MANA_POOL / Math.abs(net) : null;
      const spiritUsed = 30 + (state.windDancer ? 30 : 0) + (state.clarity ? 20 : 0);
      const spiritOverflow = spiritUsed > SPIRIT_CAP;

      return { burn, recov, net, oomSec, spiritUsed, spiritOverflow };
    }

    function syncUI() {
      const m = compute();

      toggleBtns.forEach((btn) => {
        const key = btn.dataset.manaMod;
        const active = Boolean(state[key]);
        btn.setAttribute('aria-pressed', String(active));
        const st = btn.querySelector('.mana-toggle-state');
        if (st) st.textContent = active ? 'ON' : 'OFF';
        btn.classList.toggle('is-spirit-err', key === 'clarity' && active && m.spiritOverflow);
      });

      burnValEl.textContent = `${m.burn} /s`;
      recovValEl.textContent = `${m.recov} /s`;

      const netSign = m.net >= 0 ? '+' : '';
      netValEl.textContent = `${netSign}${m.net} /s`;

      if (m.oomSec !== null && m.oomSec <= 10) {
        const formatted = `${m.oomSec.toFixed(1)} s`;
        oomValEl.textContent = formatted;
        oomBadge.textContent = `OOM @ ${m.oomSec.toFixed(1)}S`;
        oomBadge.classList.remove('is-sustained');
        stateLabelEl.textContent = 'CRITICAL OOM';
        stateLabelEl.className = 'mono metric-delta is-err';
      } else if (m.oomSec !== null) {
        oomValEl.textContent = `${m.oomSec.toFixed(1)} s`;
        oomBadge.textContent = `OOM @ ${m.oomSec.toFixed(1)}S`;
        oomBadge.classList.remove('is-sustained');
        stateLabelEl.textContent = 'SLOW DRAIN';
        stateLabelEl.className = 'mono metric-delta';
      } else {
        oomValEl.textContent = 'SUSTAINED';
        oomBadge.textContent = `SUSTAINED (${netSign}${m.net}/S)`;
        oomBadge.classList.add('is-sustained');
        stateLabelEl.textContent = 'SUSTAINED';
        stateLabelEl.className = 'mono metric-delta is-pos';
      }

      // Spirit reservation telemetry & Rule 5 inline crimson error
      spiritReadout.textContent = `${m.spiritUsed} / ${SPIRIT_CAP} Sp`;
      spiritReadout.style.color = m.spiritOverflow ? 'var(--viz-err)' : 'var(--ink-primary)';

      const ratio = Math.min(1, m.spiritUsed / SPIRIT_CAP);
      spiritFill.style.transform = `scaleX(${ratio})`;
      spiritFill.classList.toggle('is-err', m.spiritOverflow);
      spiritFill.classList.toggle('is-pos', !m.spiritOverflow && m.spiritUsed < SPIRIT_CAP);

      spiritWindRow.classList.toggle('is-disabled', !state.windDancer);
      spiritClarityRow.hidden = !state.clarity;
      spiritClarityRow.classList.toggle('is-err', m.spiritOverflow);
      restoreWindBtn.hidden = state.windDancer;

      spiritErrBanner.hidden = !m.spiritOverflow;
      if (m.spiritOverflow) {
        spiritErrTitle.textContent = `SPIRIT OVERFLOW: ${m.spiritUsed} / ${SPIRIT_CAP}`;
      }

      drawChart();
    }

    function drawChart() {
      const rect = canvas.getBoundingClientRect();
      if (rect.width < 10 || rect.height < 10) return;

      const dpr = Math.min(window.devicePixelRatio || 1, 2);
      canvas.width = Math.floor(rect.width * dpr);
      canvas.height = Math.floor(rect.height * dpr);

      const w = rect.width;
      const h = rect.height;
      const pad = { top: 20, right: 20, bottom: 30, left: 42 };
      const plotW = w - pad.left - pad.right;
      const plotH = h - pad.top - pad.bottom;

      const m = compute();
      const maxRate = 120;

      const xFor = (sec) => pad.left + (sec / 10) * plotW;
      const yFor = (val) => pad.top + plotH - (Math.min(maxRate, Math.max(0, val)) / maxRate) * plotH;

      // Analytical ramp curve over 10s boss burst window
      const burnAt = (t) => m.burn * (0.58 + 0.42 * (1 - Math.exp(-t * 0.85)));
      const recovAt = (t) => m.recov * (0.88 + 0.12 * Math.sin(t * 0.5));

      ctx.save();
      ctx.scale(dpr, dpr);
      ctx.clearRect(0, 0, w, h);

      // Horizontal 1px hairlines
      ctx.font = '10px "JetBrains Mono", monospace';
      ctx.textAlign = 'right';
      ctx.textBaseline = 'middle';
      [0, 40, 80, 120].forEach((val) => {
        const y = Math.round(yFor(val)) + 0.5;
        ctx.strokeStyle = 'rgba(232, 236, 244, 0.06)';
        ctx.lineWidth = 1;
        ctx.beginPath();
        ctx.moveTo(pad.left, y);
        ctx.lineTo(w - pad.right, y);
        ctx.stroke();

        ctx.fillStyle = '#666F82';
        ctx.fillText(`${val}`, pad.left - 8, y);
      });

      // Vertical seconds ticks
      ctx.textAlign = 'center';
      ctx.textBaseline = 'top';
      [0, 2, 4, 6, 8, 10].forEach((sec) => {
        const x = Math.round(xFor(sec)) + 0.5;
        ctx.strokeStyle = 'rgba(232, 236, 244, 0.04)';
        ctx.beginPath();
        ctx.moveTo(x, pad.top);
        ctx.lineTo(x, pad.top + plotH);
        ctx.stroke();

        ctx.fillStyle = '#666F82';
        ctx.fillText(`${sec}s`, x, pad.top + plotH + 8);
      });

      // Subtle shaded deficit/surplus ribbon between curves
      const samples = 60;
      ctx.beginPath();
      for (let i = 0; i <= samples; i++) {
        const t = (i / samples) * 10;
        const x = xFor(t);
        const y = yFor(burnAt(t));
        if (i === 0) ctx.moveTo(x, y);
        else ctx.lineTo(x, y);
      }
      for (let i = samples; i >= 0; i--) {
        const t = (i / samples) * 10;
        ctx.lineTo(xFor(t), yFor(recovAt(t)));
      }
      ctx.closePath();
      ctx.fillStyle = m.net < 0 ? 'rgba(201, 104, 115, 0.11)' : 'rgba(106, 184, 212, 0.11)';
      ctx.fill();

      // Burn curve
      ctx.beginPath();
      for (let i = 0; i <= samples; i++) {
        const t = (i / samples) * 10;
        const x = xFor(t);
        const y = yFor(burnAt(t));
        if (i === 0) ctx.moveTo(x, y);
        else ctx.lineTo(x, y);
      }
      ctx.strokeStyle = m.net < 0 ? '#C96873' : '#C8A86B';
      ctx.lineWidth = 2;
      ctx.stroke();

      // Recovery curve
      ctx.beginPath();
      for (let i = 0; i <= samples; i++) {
        const t = (i / samples) * 10;
        const x = xFor(t);
        const y = yFor(recovAt(t));
        if (i === 0) ctx.moveTo(x, y);
        else ctx.lineTo(x, y);
      }
      ctx.strokeStyle = '#6AB8D4';
      ctx.lineWidth = 2;
      ctx.stroke();

      // OOM timestamp vertical marker
      if (m.oomSec !== null && m.oomSec <= 10) {
        const ox = xFor(m.oomSec);
        ctx.save();
        ctx.setLineDash([3, 3]);
        ctx.strokeStyle = 'rgba(201, 104, 115, 0.72)';
        ctx.lineWidth = 1;
        ctx.beginPath();
        ctx.moveTo(ox, pad.top);
        ctx.lineTo(ox, pad.top + plotH);
        ctx.stroke();
        ctx.restore();

        const by = yFor(burnAt(m.oomSec));
        ctx.fillStyle = '#0B0D12';
        ctx.strokeStyle = '#C96873';
        ctx.lineWidth = 2;
        ctx.beginPath();
        ctx.arc(ox, by, 4.5, 0, Math.PI * 2);
        ctx.fill();
        ctx.stroke();

        const label = `OOM @ ${m.oomSec.toFixed(1)}s`;
        const lx = Math.min(w - pad.right - 88, Math.max(pad.left + 8, ox + 10));
        ctx.fillStyle = '#161922';
        ctx.strokeStyle = 'rgba(201, 104, 115, 0.45)';
        ctx.lineWidth = 1;
        ctx.fillRect(lx, pad.top + 6, 82, 20);
        ctx.strokeRect(lx + 0.5, pad.top + 6.5, 81, 19);

        ctx.fillStyle = '#ECEEF2';
        ctx.textAlign = 'left';
        ctx.textBaseline = 'middle';
        ctx.fillText(label, lx + 8, pad.top + 16);
      }

      // Subtle live scan hairline when Live is enabled
      if (isLive && !prefersReducedMotion) {
        const sx = xFor(cursorSec);
        ctx.strokeStyle = 'rgba(200, 168, 107, 0.28)';
        ctx.lineWidth = 1;
        ctx.beginPath();
        ctx.moveTo(sx, pad.top);
        ctx.lineTo(sx, pad.top + plotH);
        ctx.stroke();
      }

      // Minimal legend top-right
      ctx.textAlign = 'left';
      ctx.textBaseline = 'middle';
      const legX = w - pad.right - 166;
      const legY = pad.top - 9;
      ctx.fillStyle = m.net < 0 ? '#C96873' : '#C8A86B';
      ctx.fillRect(legX, legY - 2, 10, 2);
      ctx.fillStyle = '#98A0B2';
      ctx.fillText(`Burn ${m.burn}/s`, legX + 14, legY);

      ctx.fillStyle = '#6AB8D4';
      ctx.fillRect(legX + 86, legY - 2, 10, 2);
      ctx.fillStyle = '#98A0B2';
      ctx.fillText(`Recov ${m.recov}/s`, legX + 100, legY);

      ctx.restore();
    }

    function step(ts) {
      if (!isLive || !isVisible || prefersReducedMotion) {
        rafId = null;
        return;
      }
      if (!lastTs) lastTs = ts;
      const dt = Math.min((ts - lastTs) / 1000, 0.05);
      lastTs = ts;
      cursorSec = (cursorSec + dt * 1.15) % 10;
      drawChart();
      rafId = requestAnimationFrame(step);
    }

    function startLoop() {
      if (!isLive || !isVisible || prefersReducedMotion || rafId !== null) return;
      lastTs = 0;
      rafId = requestAnimationFrame(step);
    }

    function stopLoop() {
      if (rafId !== null) {
        cancelAnimationFrame(rafId);
        rafId = null;
      }
    }

    toggleBtns.forEach((btn) => {
      btn.addEventListener('click', () => {
        const key = btn.dataset.manaMod;
        state[key] = !state[key];
        syncUI();
      });
    });

    if (resolveWindBtn) {
      resolveWindBtn.addEventListener('click', () => {
        state.windDancer = false;
        syncUI();
      });
    }

    if (resolveClarityBtn) {
      resolveClarityBtn.addEventListener('click', () => {
        state.clarity = false;
        syncUI();
      });
    }

    if (restoreWindBtn) {
      restoreWindBtn.addEventListener('click', () => {
        state.windDancer = true;
        syncUI();
      });
    }

    if (playToggle) {
      playToggle.addEventListener('click', () => {
        if (prefersReducedMotion) return;
        isLive = !isLive;
        playToggle.textContent = isLive ? 'Pause' : 'Live';
        playToggle.setAttribute('aria-pressed', String(isLive));
        if (isLive) startLoop();
        else {
          stopLoop();
          drawChart();
        }
      });
    }

    if ('ResizeObserver' in window) {
      new ResizeObserver(drawChart).observe(canvas);
    }

    if ('IntersectionObserver' in window) {
      const io = new IntersectionObserver(
        (entries) => {
          isVisible = entries[0].isIntersecting;
          if (isVisible) {
            drawChart();
            startLoop();
          } else {
            stopLoop();
          }
        },
        { threshold: 0.05 }
      );
      io.observe(canvas);
    }

    syncUI();
    return drawChart;
  }

  /* ------------------------------------------------------------------------
     MODE 3: WAYSTONE REGEX (Authentic PoE 2 Mods, 50-Char Overflow + Empty)
     ------------------------------------------------------------------------ */
  function initWaystoneRegex() {
    const EXCLUDE_MODS = [
      { id: 'less_recov', name: 'Less Recovery', std: 'recov', compact: 'rec', weight: 9 },
      { id: 'minus_max', name: '-Max Res', std: 'max.*res', compact: 'm.*r', weight: 8 },
      { id: 'extra_chaos', name: 'Extra Chaos', std: 'extra ch', compact: 'x.*c', weight: 7 },
      { id: 'monster_crit', name: 'Monster Crit', std: 'crit.*ch', compact: 'cri', weight: 7 },
      { id: 'ele_pen', name: 'Ele Pen', std: 'penetr', compact: 'pen', weight: 6 },
      { id: 'temp_chains', name: 'Temporal Chains', std: 'temporal', compact: 'temp', weight: 5 },
      { id: 'burning_gnd', name: 'Burning Ground', std: 'burning gr', compact: 'burn', weight: 5 },
      { id: 'ailment_thr', name: 'Ailment Thresh', std: 'ailment th', compact: 'ail', weight: 4 }
    ];

    const INCLUDE_MODS = [
      { id: 'way_drop', name: 'Waystone Drop', std: 'waystone', compact: 'way' },
      { id: 'pack_size', name: 'Pack Size', std: 'pack size', compact: 'pack' },
      { id: 'item_rarity', name: 'Item Rarity', std: 'rarity of', compact: 'rar' },
      { id: 'rare_mon', name: 'Rare Monsters', std: 'rare mon', compact: 'rare' },
      { id: 'shrines', name: 'Extra Shrines', std: 'shrine', compact: 'shr' }
    ];

    const excludeGrid = document.getElementById('regex-exclude-grid');
    const includeGrid = document.getElementById('regex-include-grid');
    const outputEl = document.getElementById('regex-output');
    const outputWrap = document.getElementById('regex-output-wrap');
    const emptyState = document.getElementById('regex-empty-state');
    const errorBox = document.getElementById('regex-error-box');
    const errorTitle = document.getElementById('regex-error-title');
    const charCountEl = document.getElementById('regex-char-count');
    const meterFill = document.getElementById('regex-meter-fill');
    const copyBtn = document.getElementById('regex-copy-btn');
    const modeToggleBtn = document.getElementById('regex-mode-toggle');
    const compactBtn = document.getElementById('regex-compact-btn');
    const presetBtn = document.getElementById('regex-preset-btn');
    const clearBtn = document.getElementById('regex-clear-btn');
    const emptyRestoreBtn = document.getElementById('regex-empty-restore');
    const exclCountEl = document.getElementById('regex-excl-count');
    const inclCountEl = document.getElementById('regex-incl-count');
    const safeRateEl = document.getElementById('regex-safe-rate');

    if (!excludeGrid || !includeGrid || !outputEl) return;

    const isOverflowParam = params.get('overflow') === '1';

    let compactMode = false;
    const selectedExcl = new Set(
      isOverflowParam
        ? ['less_recov', 'minus_max', 'extra_chaos', 'monster_crit', 'ele_pen']
        : ['less_recov', 'minus_max', 'extra_chaos']
    );
    const selectedIncl = new Set(
      isOverflowParam
        ? ['way_drop', 'pack_size', 'item_rarity']
        : ['way_drop', 'pack_size']
    );

    function renderChips() {
      const key = compactMode ? 'compact' : 'std';

      excludeGrid.innerHTML = EXCLUDE_MODS.map((m) => {
        const active = selectedExcl.has(m.id);
        return `
          <button type="button" class="mod-chip is-excl" data-mod-group="excl" data-mod-id="${m.id}" aria-pressed="${active}">
            <span class="mod-chip-name">${m.name}</span>
            <span class="mono mod-chip-tok">!${m[key]}</span>
          </button>
        `;
      }).join('');

      includeGrid.innerHTML = INCLUDE_MODS.map((m) => {
        const active = selectedIncl.has(m.id);
        return `
          <button type="button" class="mod-chip is-incl" data-mod-group="incl" data-mod-id="${m.id}" aria-pressed="${active}">
            <span class="mod-chip-name">${m.name}</span>
            <span class="mono mod-chip-tok">${m[key]}</span>
          </button>
        `;
      }).join('');
    }

    function compile() {
      const key = compactMode ? 'compact' : 'std';
      const exclTokens = EXCLUDE_MODS.filter((m) => selectedExcl.has(m.id)).map((m) => m[key]);
      const inclTokens = INCLUDE_MODS.filter((m) => selectedIncl.has(m.id)).map((m) => m[key]);

      const parts = [];
      if (exclTokens.length) parts.push(`!"${exclTokens.join('|')}"`);
      if (inclTokens.length) parts.push(`"${inclTokens.join('|')}"`);

      const regex = parts.join(' ');
      const len = regex.length;
      const isEmpty = len === 0;
      const isOverflow = len > 50;

      exclCountEl.textContent = String(exclTokens.length);
      inclCountEl.textContent = String(inclTokens.length);

      const blockedPct = EXCLUDE_MODS.filter((m) => selectedExcl.has(m.id)).reduce(
        (sum, m) => sum + m.weight,
        0
      );
      const passRate = isEmpty ? 100 : Math.max(18, 100 - blockedPct - inclTokens.length * 4);
      safeRateEl.textContent = `${passRate}%`;

      // Empty state vs output state (Rule 5)
      outputWrap.hidden = isEmpty;
      emptyState.hidden = !isEmpty;

      if (!isEmpty) {
        outputEl.value = regex;
      } else {
        outputEl.value = '';
      }

      // Counter + Meter + Overflow Error State
      charCountEl.textContent = isOverflow
        ? `${len} / 50 CHARS \u00B7 OVERFLOW`
        : `${len} / 50 CHARS`;
      charCountEl.classList.toggle('is-err', isOverflow);
      outputEl.classList.toggle('is-err', isOverflow);

      const scale = Math.min(1, len / 50);
      meterFill.style.transform = `scaleX(${scale})`;
      meterFill.classList.toggle('is-err', isOverflow);
      meterFill.classList.toggle('is-pos', !isEmpty && !isOverflow);

      errorBox.hidden = !isOverflow;
      if (isOverflow) {
        errorTitle.textContent = `50-CHAR CLIENT CAP EXCEEDED (+${len - 50} CHARS)`;
      }

      copyBtn.disabled = isEmpty || isOverflow;
      copyBtn.setAttribute('aria-disabled', String(isEmpty || isOverflow));
      copyBtn.textContent = isOverflow ? 'Over 50-Char Limit' : 'Copy Regex';

      modeToggleBtn.textContent = compactMode
        ? 'Token Mode: Compact'
        : 'Token Mode: Standard';
    }

    function bindGrid(gridEl) {
      gridEl.addEventListener('click', (e) => {
        const chip = e.target.closest('.mod-chip');
        if (!chip) return;
        const set = chip.dataset.modGroup === 'excl' ? selectedExcl : selectedIncl;
        const id = chip.dataset.modId;
        if (set.has(id)) set.delete(id);
        else set.add(id);
        renderChips();
        compile();
      });
    }

    bindGrid(excludeGrid);
    bindGrid(includeGrid);

    const loadPreset = () => {
      compactMode = false;
      selectedExcl.clear();
      selectedIncl.clear();
      ['less_recov', 'minus_max', 'extra_chaos'].forEach((id) => selectedExcl.add(id));
      ['way_drop', 'pack_size'].forEach((id) => selectedIncl.add(id));
      renderChips();
      compile();
    };

    presetBtn.addEventListener('click', loadPreset);
    emptyRestoreBtn.addEventListener('click', loadPreset);

    clearBtn.addEventListener('click', () => {
      selectedExcl.clear();
      selectedIncl.clear();
      renderChips();
      compile();
    });

    compactBtn.addEventListener('click', () => {
      compactMode = true;
      renderChips();
      compile();
    });

    modeToggleBtn.addEventListener('click', () => {
      compactMode = !compactMode;
      renderChips();
      compile();
    });

    copyBtn.addEventListener('click', () => {
      if (copyBtn.disabled || !outputEl.value) return;
      copyToClipboard(outputEl.value, () => {
        copyBtn.textContent = 'Copied to Clipboard';
        window.setTimeout(() => {
          if (!copyBtn.disabled) copyBtn.textContent = 'Copy Regex';
        }, 1600);
      });
    });

    renderChips();
    compile();
  }

  /* ------------------------------------------------------------------------
     6. ACT IV — CLICK-THROUGH OVERLAY SANDBOX
     ------------------------------------------------------------------------ */
  function initOverlaySandbox() {
    const hudToggles = Array.from(document.querySelectorAll('[data-hud]'));
    const hudPanels = Array.from(document.querySelectorAll('[data-hud-panel]'));
    const emptyState = document.getElementById('hud-empty-state');
    const restoreBtn = document.getElementById('hud-restore-btn');
    const runSweepBtn = document.getElementById('run-sweep-btn');
    const sweepCounter = document.getElementById('sweep-counter');
    const sweepSlots = Array.from(document.querySelectorAll('#sweep-slots .sweep-slot'));
    const simBtn = document.getElementById('hud-sim-btn');
    const deltaBar = document.getElementById('hud-delta-bar');
    const deltaVal = document.getElementById('hud-delta-val');
    const whisperIdx = document.getElementById('whisper-idx');
    const whisperMsg = document.getElementById('whisper-msg');
    const whisperBtns = Array.from(document.querySelectorAll('[data-whisper-cmd]'));

    const hudState = { f9: true, f6: true, ctrld: true, tab: true };
    let sweepTimer = null;

    function syncHud() {
      let visibleCount = 0;
      hudToggles.forEach((btn) => {
        const key = btn.dataset.hud;
        const on = Boolean(hudState[key]);
        if (on) visibleCount += 1;
        btn.classList.toggle('is-on', on);
        btn.setAttribute('aria-pressed', String(on));
        const st = btn.querySelector('.hotkey-state');
        if (st) st.textContent = on ? 'ON' : 'OFF';
      });

      hudPanels.forEach((panel) => {
        const key = panel.dataset.hudPanel;
        panel.classList.toggle('is-hidden', !hudState[key]);
      });

      if (emptyState) {
        emptyState.hidden = visibleCount > 0;
      }
    }

    hudToggles.forEach((btn) => {
      btn.addEventListener('click', () => {
        const key = btn.dataset.hud;
        hudState[key] = !hudState[key];
        syncHud();
      });
    });

    if (restoreBtn) {
      restoreBtn.addEventListener('click', () => {
        hudState.f9 = true;
        hudState.f6 = true;
        hudState.ctrld = true;
        hudState.tab = true;
        syncHud();
      });
    }

    // F6 Live 1/10 -> 10/10 Sweep Capture Sequence
    if (runSweepBtn && sweepSlots.length) {
      runSweepBtn.addEventListener('click', () => {
        if (!hudState.f6) {
          hudState.f6 = true;
          syncHud();
        }
        if (sweepTimer) {
          clearInterval(sweepTimer);
          sweepTimer = null;
        }

        if (prefersReducedMotion) {
          sweepSlots.forEach((s) => {
            s.className = 'sweep-slot is-done';
          });
          if (sweepCounter) sweepCounter.textContent = '10 / 10 SYNCED';
          return;
        }

        runSweepBtn.disabled = true;
        runSweepBtn.textContent = 'Sweeping...';
        sweepSlots.forEach((s) => {
          s.className = 'sweep-slot';
        });

        let idx = 0;
        const stepSlot = () => {
          if (idx > 0) {
            sweepSlots[idx - 1].className = 'sweep-slot is-done';
          }
          if (idx >= sweepSlots.length) {
            clearInterval(sweepTimer);
            sweepTimer = null;
            if (sweepCounter) sweepCounter.textContent = '10 / 10 SYNCED';
            runSweepBtn.disabled = false;
            runSweepBtn.textContent = 'Run Sweep';
            return;
          }
          const current = sweepSlots[idx];
          current.className = 'sweep-slot is-scanning is-loading';
          if (sweepCounter) sweepCounter.textContent = `${idx + 1} / 10 CAPTURING`;
          idx += 1;
        };

        stepSlot();
        sweepTimer = window.setInterval(stepSlot, 160);
      });
    }

    // Ctrl+D PoB2 Slot Simulation shimmer
    if (simBtn && deltaBar && deltaVal) {
      let equipped = false;
      simBtn.addEventListener('click', () => {
        simBtn.disabled = true;
        deltaBar.classList.remove('is-loading');
        void deltaBar.offsetWidth;
        deltaBar.classList.add('is-loading');

        window.setTimeout(() => {
          deltaBar.classList.remove('is-loading');
          equipped = !equipped;
          if (equipped) {
            deltaVal.textContent = '54.9K DPS (+8.5K)';
            simBtn.textContent = 'Revert Weapon 1';
          } else {
            deltaVal.textContent = '+18.4% POB2 DPS';
            simBtn.textContent = 'Simulate in Weapon 1';
          }
          simBtn.disabled = false;
        }, prefersReducedMotion ? 40 : 220);
      });
    }

    // Tab Whisper Queue macro buttons
    const whispers = [
      '@Kael_Merc: WTB Alloy Crossbow 5 Ex',
      '@Vex_Deadeye: WTB T15 Waystone Pack 2 Ex',
      '@Soren_Smith: WTB Mana Leech Gloves 8 Ex'
    ];
    let whisperPos = 0;

    whisperBtns.forEach((btn) => {
      btn.addEventListener('click', () => {
        const cmd = btn.dataset.whisperCmd;
        if (whisperMsg) whisperMsg.textContent = `Sent: ${cmd}`;
        window.setTimeout(() => {
          whisperPos = (whisperPos + 1) % whispers.length;
          if (whisperIdx) whisperIdx.textContent = `${whisperPos + 1}/${whispers.length}`;
          if (whisperMsg) whisperMsg.textContent = whispers[whisperPos];
        }, 1100);
      });
    });

    syncHud();
  }

  /* ------------------------------------------------------------------------
     7. ACT V — SURFACE REFERENCE INDEX (3fr / 9fr Split + Keyboard Nav)
     ------------------------------------------------------------------------ */
  function initSurfaceIndex() {
    const entries = Array.from(document.querySelectorAll('[data-surface]'));
    const img = document.getElementById('surface-img');
    const caption = document.getElementById('surface-caption-text');
    const prevBtn = document.getElementById('surface-prev');
    const nextBtn = document.getElementById('surface-next');
    const stage = document.getElementById('surface-stage');

    if (!entries.length || !img) return;

    const SURFACES = [
      {
        src: 'assets/screen-craft-studio.jpg',
        alt: 'OMEN Craft Studio (Tab 5) with PoE 2 1.0.1.1 empirical weights, 9-category crafting bar, 34 Omens & Sagas, and Goal Calculator exact odds',
        label: '01 / 08 \u00B7 CRAFT STUDIO & EMPIRICAL SIMULATOR'
      },
      {
        src: 'assets/screen-overview.jpg',
        alt: 'OMEN Live Overview Command Center with 185.2k Clear DPS, 12.0k eHP, 5/5 checks clean, Target Gap tracker, and Next 3 Moves',
        label: '02 / 08 \u00B7 LIVE OVERVIEW COMMAND CENTER'
      },
      {
        src: 'assets/screen-passive-tree.jpg',
        alt: 'OMEN Passive Tree with 5,459-node PoE 2 1.0.1 atlas, Weapon Set I/II/III paths, 3-tier LOD offline art, Target Diff, and Liquid Emotion anoints',
        label: '03 / 08 \u00B7 PASSIVE TREE, WS I/II/III & TARGET DIFF'
      },
      {
        src: 'assets/screen-shopper.jpg',
        alt: 'OMEN Build Diagnosis and Smart Item Shopper with 1-click Fix pills, Instant Buyout, Safe Attrs, and Equippable Now defaults',
        label: '04 / 08 \u00B7 BUILD DIAGNOSIS & SMART SHOPPER'
      },
      {
        src: 'assets/screen-skills.jpg',
        alt: 'OMEN Skills, Links and Target Build Gem Diff Glass G-Menu surface with accurate PoE 2 1.0.1 Spirit reservation math',
        label: '05 / 08 \u00B7 SKILLS, LINKS & TARGET GEM DIFF'
      },
      {
        src: 'assets/screen-gear.jpg',
        alt: 'OMEN Equipment Paperdoll, Buy vs. Craft Advisor, and PoB2 Craft Lab with Whittling Brick Warnings and Craft Studio handoff',
        label: '06 / 08 \u00B7 GEAR PAPERDOLL, CRAFT LAB & BUY VS. CRAFT'
      },
      {
        src: 'assets/screen-temple.jpg',
        alt: 'OMEN Vaal Temple Solver with 9x9 interactive board, Snake Chain & Easy Vaal Infusers strategies, and numbered console steps',
        label: '07 / 08 \u00B7 VAAL TEMPLE SOLVER (TOOLS DRAWER)'
      },
      {
        src: 'assets/screen-waystones.jpg',
        alt: 'OMEN Tools Drawer featuring 60-map Batch Waystone and Tablet Scanner, bricked-only 50-char Stash Regex, Economy, ROI, and Chat Macros',
        label: '08 / 08 \u00B7 BATCH WAYSTONES, ECONOMY & MACROS'
      }
    ];

    let activeIdx = 0;

    function select(idx) {
      activeIdx = (idx + SURFACES.length) % SURFACES.length;
      const item = SURFACES[activeIdx];

      entries.forEach((btn, i) => {
        const active = i === activeIdx;
        btn.classList.toggle('is-active', active);
        btn.setAttribute('aria-selected', String(active));
      });

      if (caption) caption.textContent = item.label;
      if (stage) stage.setAttribute('aria-labelledby', `stab-${activeIdx}`);

      if (prefersReducedMotion) {
        img.src = item.src;
        img.alt = item.alt;
        return;
      }

      img.classList.add('is-fading');
      window.setTimeout(() => {
        img.src = item.src;
        img.alt = item.alt;
        img.classList.remove('is-fading');
      }, 110);
    }

    entries.forEach((btn, i) => {
      btn.addEventListener('click', () => select(i));
    });

    if (prevBtn) prevBtn.addEventListener('click', () => select(activeIdx - 1));
    if (nextBtn) nextBtn.addEventListener('click', () => select(activeIdx + 1));

    const surfacesSection = document.getElementById('surfaces');
    document.addEventListener('keydown', (e) => {
      const tag = document.activeElement && document.activeElement.tagName;
      if (tag === 'INPUT' || tag === 'TEXTAREA') return;
      if (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight') return;

      // Only step surfaces when section is in view or focused inside it
      const inside = surfacesSection && surfacesSection.contains(document.activeElement);
      const rect = surfacesSection ? surfacesSection.getBoundingClientRect() : null;
      const inView = rect && rect.top < window.innerHeight * 0.7 && rect.bottom > window.innerHeight * 0.2;
      if (!inside && !inView) return;

      if (e.key === 'ArrowRight') select(activeIdx + 1);
      if (e.key === 'ArrowLeft') select(activeIdx - 1);
    });
  }

  /* ------------------------------------------------------------------------
     8. ACT VI — RELEASE & INSTALL ACTIONS
     ------------------------------------------------------------------------ */
  function initInstallActions() {
    const dlBtn = document.getElementById('download-exe-btn');
    const dlLabel = document.getElementById('download-exe-label');
    const dlFeedback = document.getElementById('download-feedback');
    const copySourceBtn = document.getElementById('copy-source-btn');
    const sourceCmd = document.getElementById('source-cmd');
    const copyShaBtn = document.getElementById('copy-sha-btn');

    const FULL_SHA = 'a01a9ec631c9923290a8ddcd10803923a4b02a4886f477fc55e252d574ace283';
    const RELEASE_EXE_URL = 'https://github.com/omen-poe2/omen/releases/download/v8.8.0/Omen_8.8.0_x64-setup.exe';

    if (dlBtn && dlLabel && dlFeedback) {
      dlBtn.addEventListener('click', () => {
        if (dlBtn.disabled) return;
        dlBtn.disabled = true;
        dlLabel.textContent = 'Starting v8.8.0 download...';

        window.setTimeout(() => {
          dlBtn.disabled = false;
          dlLabel.textContent = 'Download Omen_8.8.0_x64-setup.exe';
          dlFeedback.hidden = false;
          dlFeedback.innerHTML =
            'Windows x64 installer with Ed25519 auto-updates (<code>Omen_8.8.0_x64-setup.exe</code> &middot; 12.9 MB). ' +
            'Direct link: <a href="' + RELEASE_EXE_URL + '" target="_blank" rel="noopener noreferrer">Download v8.8.0 &#8599;</a> &middot; ' +
            '<a href="https://github.com/omen-poe2/omen/releases/latest" target="_blank" rel="noopener noreferrer">All Assets &amp; Portable ZIP &#8599;</a>.';
          window.open(RELEASE_EXE_URL, '_blank', 'noopener,noreferrer');
        }, prefersReducedMotion ? 40 : 220);
      });
    }

    if (copySourceBtn && sourceCmd) {
      copySourceBtn.addEventListener('click', () => {
        copyToClipboard(sourceCmd.textContent.trim(), () => {
          copySourceBtn.textContent = 'Copied';
          window.setTimeout(() => {
            copySourceBtn.textContent = 'Copy';
          }, 1600);
        });
      });
    }

    if (copyShaBtn) {
      copyShaBtn.addEventListener('click', () => {
        copyToClipboard(FULL_SHA, () => {
          const orig = copyShaBtn.textContent;
          copyShaBtn.textContent = 'SHA-256 Copied';
          window.setTimeout(() => {
            copyShaBtn.textContent = orig;
          }, 1600);
        });
      });
    }
  }

  /* ------------------------------------------------------------------------
     CLIPBOARD HELPER
     ------------------------------------------------------------------------ */
  function copyToClipboard(text, onDone) {
    if (navigator.clipboard && navigator.clipboard.writeText) {
      navigator.clipboard.writeText(text).then(onDone).catch(() => fallbackCopy(text, onDone));
    } else {
      fallbackCopy(text, onDone);
    }
  }

  function fallbackCopy(text, onDone) {
    const ta = document.createElement('textarea');
    ta.value = text;
    ta.setAttribute('readonly', '');
    ta.style.position = 'fixed';
    ta.style.opacity = '0';
    document.body.appendChild(ta);
    ta.select();
    try {
      document.execCommand('copy');
    } catch (_) {
      // ignore clipboard restriction in non-secure contexts
    }
    document.body.removeChild(ta);
    if (typeof onDone === 'function') onDone();
  }

  /* ------------------------------------------------------------------------
     BOOT
     ------------------------------------------------------------------------ */
  initReveals();
  initMobileNav();
  initHeroTabs();
  initWorkbench();
  initOverlaySandbox();
  initSurfaceIndex();
  initInstallActions();
})();
