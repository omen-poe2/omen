/* ==========================================================================
   Omen — "No Thinking Required" Vaal Temple Solver & Interactive 9x9 Coach
   100% GGG ToS-Safe: Manual user-initiated screenshot paste/drop/upload only.
   Zero automated screen capture, zero OCR, zero memory reads.
   ========================================================================== */
(() => {
  "use strict";
  window.OmenModules = window.OmenModules || {};

  window.OmenModules.createToolsTemple = function createToolsTemple(ctx) {
    const LOCAL_STORAGE_KEY = "omen_vaal_temple_state_v1";
    const COLS = "ABCDEFGHI";
    const ENTRANCE_IDX = 76; // E9
    const ATZIRI_IDX = 4;    // E1
    const COMPASS_SHORT = { 1: "NE", 2: "SE", 4: "SW", 8: "NW" };
    const DEFAULT_PATHS = [5, 10, 3, 6, 12, 9, 7, 14, 13, 11, 15];
    const BIOME_CHOICES = [
      { id: "", label: "None (Auto)" },
      { id: "Forest", label: "Forest (+60% Lineage/Rares)" },
      { id: "Grass", label: "Grass (Currency Tiers)" },
      { id: "Water", label: "Water (+20% Chest Currency)" },
      { id: "Swamp", label: "Swamp (+8% Packs)" },
      { id: "Mountain", label: "Mountain (+60% Runes/Tablets)" },
      { id: "Desert", label: "Desert (2x Rare Eff)" }
    ];
    const AREA_CHOICES = [
      { id: "Present", label: "Before Doryani" },
      { id: "Below 75", label: "Below Lv 75" },
      { id: "75+", label: "Level 75+" }
    ];

    let T = null;
    let bridgePromise = null;
    let bridgeError = "";
    let isActive = false;
    let initialized = false;
    let solving = false;
    let solveSeq = 0;
    let saveTimer = null;

    let templeState = null;
    let undoSnapshot = null;
    let currentPlan = null;
    let currentGuide = null;
    let currentFuture = null;
    let currentBossRoute = null;
    let economyData = null;
    let economyFetchedAt = 0;
    let economyLoading = false;

    let boardView = "this_turn"; // this_turn | current | after_run | future
    let boardOrientation = "diamond"; // diamond (exact PoE 2 in-game 45-deg Console) | square
    let settingsOpen = false;
    let selectedTileIdx = null;
    let highlightedTileIdx = null;
    let customBuilderOn = false;
    let customBuilderRoom = "garrison";
    let customCodeDraft = "";
    let customCodeError = "";
    let uromotiRoomPick = "smithy";

    // Screenshot capture & Visual Uncertainty Fixer state
    let captureBusy = false;
    let captureError = "";
    let pendingCapture = null; // { captureData, imgUrl, crops: Map<string, string>, boardFixes: {}, conflictFixes: {}, handFixes: {}, invFixes: {}, rewardFixes: {} }
    let justFinishedConsole = false;

    // Ancient Reliquary Unique Lookup state
    let uniqueQuery = "";
    let uniqueLoading = false;
    let uniqueError = "";
    let uniqueMatches = [];

    // -----------------------------------------------------------------------
    // Helpers
    // -----------------------------------------------------------------------
    function defaultAreaTierFromLevel() {
      const lv = Number((ctx.state && ctx.state.level) || 1);
      if (lv < 45) return "Present";
      if (lv < 75) return "Below 75";
      return "75+";
    }

    function ensureOmenProps(st) {
      if (!st || typeof st !== "object") return st;
      const cur = (st.omen && typeof st.omen === "object") ? st.omen : {};
      st.omen = {
        richesOfTheEmpire: cur.richesOfTheEmpire === true,
        protectedTreasures: cur.protectedTreasures === true,
        preferredBiome: typeof cur.preferredBiome === "string" ? cur.preferredBiome : "",
        areaTier: ["Present", "Below 75", "75+"].includes(cur.areaTier) ? cur.areaTier : defaultAreaTierFromLevel(),
        juatalotliDropFix: cur.juatalotliDropFix !== false,
        economyWeights: (economyData && economyData.solverWeights) ? economyData.solverWeights : (cur.economyWeights || null)
      };
      return st;
    }

    function cloneState(st) {
      try {
        return JSON.parse(JSON.stringify(st));
      } catch (_) {
        return st;
      }
    }

    function pushUndo() {
      if (templeState) undoSnapshot = cloneState(templeState);
    }

    function fmtCoord(i) {
      if (!Number.isInteger(i) || i < 0 || i >= 81) return "";
      if (T && typeof T.coord === "function") {
        try { return String(T.coord(i)); } catch (_) {}
      }
      return COLS[i % 9] + (1 + Math.floor(i / 9));
    }

    function parseCoordStr(str) {
      const m = String(str || "").trim().toUpperCase().match(/^([A-I])([1-9])$/);
      if (!m) return -1;
      const c = COLS.indexOf(m[1]);
      const r = Number(m[2]) - 1;
      return r * 9 + c;
    }

    function formatMaskShort(mask) {
      const n = Number(mask || 0);
      const parts = [];
      if (n & 1) parts.push(COMPASS_SHORT[1]);
      if (n & 2) parts.push(COMPASS_SHORT[2]);
      if (n & 4) parts.push(COMPASS_SHORT[4]);
      if (n & 8) parts.push(COMPASS_SHORT[8]);
      return parts.join(" · ") || "4-way";
    }

    function formatMaskLong(mask) {
      if (T && typeof T.pathName === "function") {
        try {
          const out = T.pathName(mask);
          if (out) return out;
        } catch (_) {}
      }
      return formatMaskShort(mask);
    }

    function roomName(id) {
      if (!id) return "Empty";
      if (T && T.rooms && T.rooms[id] && T.rooms[id].name) return T.rooms[id].name;
      return String(id).charAt(0).toUpperCase() + String(id).slice(1);
    }

    function roomMaxTier(id) {
      if (T && T.rooms && T.rooms[id] && Number.isInteger(T.rooms[id].max)) return T.rooms[id].max;
      return 1;
    }

    function romanTier(t) {
      const n = Number(t || 0);
      if (T && Array.isArray(T.roman) && T.roman[n]) return T.roman[n];
      return ["", "I", "II", "III", "IV"][n] || "";
    }

    function plainMedallionLabel(itemKey) {
      if (!itemKey) return "";
      const key = String(itemKey);
      if (T && T.PLAIN_MEDALLION_MAP && T.PLAIN_MEDALLION_MAP[key]) {
        const entry = T.PLAIN_MEDALLION_MAP[key];
        if (typeof entry === "string") return entry;
        if (entry && (entry.label || entry.plain)) {
          return entry.vaal ? `${entry.label || entry.plain} (${entry.vaal})` : (entry.label || entry.plain);
        }
      }
      if (key.startsWith("add:")) {
        return `Add ${roomName(key.slice(4))} (Uromoti)`;
      }
      const fallback = {
        lock: "Protect / Lock Room (Juatalotli)",
        upgrade: "Upgrade +1 Tier (Quipolatl)",
        reroll: "Reroll Console Hand (Puhuarte)",
        extra: "Extra Architect Reward (Estazunti)",
        reward: "Reroll Architect Reward (Hayoxi)",
        waystone: "Add Waystone Mod (Zantipi)"
      };
      if (fallback[key]) return fallback[key];
      if (T && T.medallions && T.medallions[key]) {
        const meta = T.medallions[key];
        return Array.isArray(meta) ? `${meta[0]} — ${meta[1]}` : String(meta);
      }
      return key;
    }

    function formatPrice(ex, div) {
      const exN = Number(ex || 0);
      const divN = Number(div || 0);
      if (exN <= 0 && divN <= 0) return "";
      const fmt = ctx.formatExDivPrice(exN > 0 ? exN : null, divN > 0 ? divN : null, "");
      if (fmt && fmt.short) return `~${fmt.short}`;
      if (divN >= 0.5) return `~${divN.toFixed(2)} Div`;
      return `~${Math.round(exN)} Ex`;
    }

    function getRoomEconomy(roomId) {
      if (!economyData || !economyData.roomValues || !roomId) return null;
      return economyData.roomValues[roomId] || null;
    }

    function getInfuserPriceBadge() {
      if (!economyData) return "";
      const rv = getRoomEconomy("smithy");
      if (rv && (rv.estEx > 0 || rv.estDiv > 0)) return formatPrice(rv.estEx, rv.estDiv);
      const items = economyData.items;
      if (items && typeof items === "object") {
        const vals = Array.isArray(items) ? items : Object.values(items);
        const hit = vals.find(it => it && /infuser/i.test(String(it.name || it.key || "")));
        if (hit && (hit.ex > 0 || hit.div > 0)) return formatPrice(hit.ex, hit.div);
      }
      return "";
    }

    function resolveTileImgUrl(id) {
      if (!id || id === "path") return "";
      if (T && typeof T.tileIconUrl === "function") {
        try {
          const u = T.tileIconUrl(id);
          if (u) return u;
        } catch (_) {}
      }
      return "";
    }

    function resolveMedallionImgUrl(itemKey) {
      if (!itemKey) return "";
      if (T && typeof T.medallionIconUrl === "function") {
        try {
          const u = T.medallionIconUrl(itemKey);
          if (u) return u;
        } catch (_) {}
      }
      return "";
    }

    function renderSafeImg(url, cls, fallbackText) {
      if (!url) {
        return `<span class="temple-tile-fallback">${ctx.escHtml(fallbackText)}</span>`;
      }
      return `<img class="${cls}" src="${ctx.escHtml(url)}" alt="" draggable="false" onerror="this.style.display='none';if(this.nextElementSibling)this.nextElementSibling.style.display='inline-flex';" /><span class="temple-tile-fallback" style="display:none;">${ctx.escHtml(fallbackText)}</span>`;
    }

    function shortTileAbbr(id) {
      if (!id) return "";
      const map = {
        garrison: "GAR", commander: "CMD", armoury: "ARM", smithy: "SMY",
        spymaster: "SPY", legion: "LEG", synth: "SYN", transcendent: "TRN",
        surgeon: "SRG", golem: "GLM", alchemy: "ALC", thaumaturge: "THM",
        corruption: "COR", sacrifice: "SAC", generator: "GEN", vault: "VLT",
        architect: "ARC", access: "KEY", reward: "CUR", gems: "GEM",
        augments: "AUG", tablets: "TAB", uniques: "UNQ", extraction: "EXT",
        atziri: "ATZ"
      };
      return map[id] || String(id).slice(0, 3).toUpperCase();
    }

    // -----------------------------------------------------------------------
    // Lazy ESM Bridge Loading + Persistence + Economy
    // -----------------------------------------------------------------------
    async function ensureBridge() {
      if (T) return T;
      if (!bridgePromise) {
        const url = new URL("./assets/temple/bridge.mjs", window.location.href).href;
        bridgePromise = import(url)
          .then((mod) => {
            T = mod;
            bridgeError = "";
            return mod;
          })
          .catch((err) => {
            bridgePromise = null;
            bridgeError = `Vaal Temple solver module could not be loaded (${err && err.message ? err.message : "unavailable"}).`;
            throw err;
          });
      }
      return bridgePromise;
    }

    function hydrateStateSafely(raw) {
      if (!T || !raw) return null;
      try {
        const jsonStr = typeof raw === "string" ? raw : JSON.stringify(raw);
        let parsedObj = null;
        try { parsedObj = typeof raw === "string" ? JSON.parse(raw) : raw; } catch (_) {}
        let restored = null;
        if (typeof T.restoreState === "function") {
          try {
            restored = T.restoreState(jsonStr);
          } catch (_) {
            if (parsedObj) restored = T.restoreState(parsedObj);
          }
        }
        if (restored && typeof restored === "object") {
          if (parsedObj && parsedObj.omen && typeof parsedObj.omen === "object") {
            restored.omen = { ...(restored.omen || {}), ...parsedObj.omen };
          }
          return ensureOmenProps(restored);
        }
      } catch (_) {}
      return null;
    }

    async function fetchEconomy(force = false, solveAfter = true) {
      if (!ctx.isLocalBridge) return;
      if (!force && economyData && (Date.now() - economyFetchedAt) < 60000) return;
      economyLoading = true;
      if (solveAfter) render();
      try {
        const resp = await ctx.apiFetch("/api/temple/economy", { cache: "no-store" });
        const data = await resp.json().catch(() => null);
        if (data && data.ok) {
          economyData = data;
          economyFetchedAt = Date.now();
          if (templeState && data.solverWeights) {
            ensureOmenProps(templeState);
            templeState.omen.economyWeights = data.solverWeights;
          }
        }
      } catch (_) {
      } finally {
        economyLoading = false;
        if (solveAfter) {
          if (templeState && T) {
            await runSolve();
          } else {
            render();
          }
        }
      }
    }

    async function loadPersistedState() {
      let loaded = null;
      if (ctx.isLocalBridge) {
        try {
          const resp = await ctx.apiFetch("/api/temple/state", { cache: "no-store" });
          const data = await resp.json().catch(() => null);
          if (data && data.ok && data.exists && data.state) {
            loaded = hydrateStateSafely(data.state);
          }
        } catch (_) {}
      }
      if (!loaded) {
        try {
          const rawLocal = localStorage.getItem(LOCAL_STORAGE_KEY);
          if (rawLocal) loaded = hydrateStateSafely(rawLocal);
        } catch (_) {}
      }
      if (!loaded && T && typeof T.initialState === "function") {
        loaded = ensureOmenProps(T.initialState());
      }
      templeState = loaded;
      if (templeState && templeState.layout) customCodeDraft = templeState.layout;
    }

    function schedulePersist() {
      if (!templeState) return;
      try {
        localStorage.setItem(LOCAL_STORAGE_KEY, JSON.stringify(templeState));
      } catch (_) {}
      if (!ctx.isLocalBridge) return;
      clearTimeout(saveTimer);
      saveTimer = setTimeout(() => {
        if (!templeState || !ctx.isLocalBridge) return;
        ctx.apiFetch("/api/temple/state", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ state: templeState })
        }).catch(() => {});
      }, 450);
    }

    function normalizeEconomyForBridge(econ) {
      if (!econ || typeof econ !== "object") return econ;
      const rv = econ.roomValues;
      if (!rv || typeof rv !== "object") return econ;
      const normRv = {};
      for (const [k, entry] of Object.entries(rv)) {
        if (!entry || typeof entry !== "object") {
          normRv[k] = entry;
          continue;
        }
        normRv[k] = {
          ...entry,
          ex: entry.ex ?? entry.estEx ?? 0,
          div: entry.div ?? entry.estDiv ?? 0,
          item: entry.item ?? entry.anchorItem ?? null
        };
      }
      return { ...econ, roomValues: normRv };
    }

    async function runSolve() {
      if (!T || !templeState) {
        render();
        return;
      }
      ensureOmenProps(templeState);
      const seq = ++solveSeq;
      solving = true;
      render();
      try {
        const plan = await T.solveTemple(templeState);
        if (seq !== solveSeq) return;
        currentPlan = plan || null;
        const projBoard = (currentPlan && Array.isArray(currentPlan.board)) ? currentPlan.board : templeState.board;
        currentFuture = null;
        currentBossRoute = null;
        try {
          if (typeof T.planTurnSync === "function") {
            currentFuture = T.planTurnSync({ ...templeState, board: projBoard, hand: null });
          }
          if (typeof T.bossRoute === "function") {
            currentBossRoute = T.bossRoute(projBoard);
          }
        } catch (_) {}
        if (typeof T.buildNoThinkingGuide === "function") {
          currentGuide = T.buildNoThinkingGuide(templeState, currentPlan, normalizeEconomyForBridge(economyData));
        } else {
          currentGuide = null;
        }
      } catch (err) {
        if (seq !== solveSeq) return;
        currentPlan = null;
        currentGuide = {
          phase: templeState.phase || "setup",
          headline: "Ready for your Vaal Temple Console",
          subline: err && err.message ? err.message : "Paste a Console screenshot (Ctrl+V) or click Load Sample Temple.",
          consoleSteps: [],
          insideTemple: {},
          summaryStats: {}
        };
      } finally {
        if (seq === solveSeq) {
          solving = false;
          render();
        }
      }
    }

    function commitStateChange(nextState, saveUndo = true) {
      if (!nextState) return;
      if (saveUndo) pushUndo();
      templeState = ensureOmenProps(nextState);
      if (templeState.layout && !customCodeDraft) customCodeDraft = templeState.layout;
      schedulePersist();
      runSolve();
    }

    // -----------------------------------------------------------------------
    // Screenshot Capture & 140x140 Visual Uncertainty Crop Builder
    // -----------------------------------------------------------------------
    function clearPendingCapture() {
      if (pendingCapture && pendingCapture.imgUrl) {
        try { URL.revokeObjectURL(pendingCapture.imgUrl); } catch (_) {}
      }
      pendingCapture = null;
    }

    function loadBlobAsImage(blob) {
      return new Promise((resolve, reject) => {
        const url = URL.createObjectURL(blob);
        const img = new Image();
        img.onload = () => resolve({ img, url });
        img.onerror = (e) => {
          try { URL.revokeObjectURL(url); } catch (_) {}
          reject(e || new Error("Could not decode image"));
        };
        img.src = url;
      });
    }

    function makeSquareCropDataUrl(img, cx, cy, boxW, boxH, srcW, srcH) {
      try {
        const scaleX = srcW > 0 ? (img.naturalWidth / srcW) : 1;
        const scaleY = srcH > 0 ? (img.naturalHeight / srcH) : 1;
        const rcx = cx * scaleX;
        const rcy = cy * scaleY;
        const halfW = Math.max(24, (boxW * scaleX) / 2);
        const halfH = Math.max(24, (boxH * scaleY) / 2);
        const sx = Math.max(0, Math.min(img.naturalWidth - 1, Math.round(rcx - halfW)));
        const sy = Math.max(0, Math.min(img.naturalHeight - 1, Math.round(rcy - halfH)));
        const sw = Math.max(1, Math.min(img.naturalWidth - sx, Math.round(halfW * 2)));
        const sh = Math.max(1, Math.min(img.naturalHeight - sy, Math.round(halfH * 2)));
        const cv = document.createElement("canvas");
        cv.width = 140;
        cv.height = 140;
        const c2d = cv.getContext("2d");
        if (!c2d) return "";
        c2d.fillStyle = "#06070b";
        c2d.fillRect(0, 0, 140, 140);
        c2d.drawImage(img, sx, sy, sw, sh, 0, 0, 140, 140);
        return cv.toDataURL("image/png");
      } catch (_) {
        return "";
      }
    }

    function buildReviewSession(captureData, img, imgUrl) {
      const crops = {};
      const boardFixes = {};
      const conflictFixes = {};
      const handFixes = {};
      const invFixes = {};
      const rewardFixes = {};
      const srcW = Number(captureData.width || img.naturalWidth || 1);
      const srcH = Number(captureData.height || img.naturalHeight || 1);
      const geom = captureData.geometry;

      const uncertain = Array.isArray(captureData.uncertain) ? captureData.uncertain : [];
      if (geom) {
        for (const i of uncertain) {
          const cx = geom.x + ((i % 9) - Math.floor(i / 9)) * geom.dx;
          const cy = geom.y + ((i % 9) + Math.floor(i / 9)) * geom.dy;
          crops[`board:${i}`] = makeSquareCropDataUrl(img, cx, cy, geom.dx * 2.5, geom.dy * 2.5, srcW, srcH);
          const guess = captureData.board && captureData.board[i];
          boardFixes[i] = guess && guess.id ? guess.id : "";
        }
        const conflicts = captureData.conflicts && typeof captureData.conflicts === "object" ? captureData.conflicts : {};
        for (const key of Object.keys(conflicts)) {
          const i = Number(key);
          const cx = geom.x + ((i % 9) - Math.floor(i / 9)) * geom.dx;
          const cy = geom.y + ((i % 9) + Math.floor(i / 9)) * geom.dy;
          crops[`conflict:${i}`] = makeSquareCropDataUrl(img, cx, cy, geom.dx * 2.5, geom.dy * 2.5, srcW, srcH);
          conflictFixes[i] = true; // default: mark as converted / used-to-be-a-room
        }
      }

      const inspectTray = (tray, prefix, targetFixes) => {
        if (!tray || !Array.isArray(tray.items)) return;
        const pos = Array.isArray(tray.positions) ? tray.positions : [];
        tray.items.forEach((item, idx) => {
          if (item == null || tray.partial) {
            const p = pos[idx];
            if (p) {
              const sz = Number(p.size || 64) * 1.9;
              crops[`${prefix}:${idx}`] = makeSquareCropDataUrl(img, p.x, p.y, sz, sz, srcW, srcH);
            }
            if (item == null) targetFixes[idx] = "";
            else targetFixes[idx] = typeof item === "string" ? item : (item.id || "");
          }
        });
      };
      inspectTray(captureData.hand, "hand", handFixes);
      inspectTray(captureData.inventory, "inv", invFixes);
      inspectTray(captureData.rewards, "reward", rewardFixes);

      return {
        captureData,
        imgUrl,
        crops,
        boardFixes,
        conflictFixes,
        handFixes,
        invFixes,
        rewardFixes
      };
    }

    async function handleImageBlob(blob) {
      if (!blob) return;
      try {
        await ensureBridge();
      } catch (_) {
        render();
        return;
      }
      if (!templeState) await loadPersistedState();
      captureBusy = true;
      captureError = "";
      clearPendingCapture();
      render();

      let imgObj = null;
      try {
        imgObj = await loadBlobAsImage(blob);
        const captureData = await T.parseScreenshotBlob(blob);
        if (!captureData || captureData.error) {
          const errCode = captureData && captureData.error ? String(captureData.error) : "unreadable";
          const friendly = {
            picture: "Could not read that image. Copy a fresh screenshot of the Vaal Temple Console.",
            hidden: "Browser privacy mode blocked pixel reading on Canvas.",
            icons: "Temple template icons failed to load. Refresh and retry.",
            board: "Could not locate the 9x9 Vaal Temple Console grid — make sure the full Console is visible."
          }[errCode] || `Could not read Vaal Temple Console (${errCode}). Make sure the full 9x9 Console is visible.`;
          captureError = friendly;
          if (imgObj && imgObj.url) URL.revokeObjectURL(imgObj.url);
          return;
        }

        const hasUncertain = Array.isArray(captureData.uncertain) && captureData.uncertain.length > 0;
        const hasConflicts = captureData.conflicts && Object.keys(captureData.conflicts).length > 0;
        const hasPartialTray = Boolean(
          (captureData.hand && (captureData.hand.partial || (Array.isArray(captureData.hand.items) && captureData.hand.items.some(x => x == null))))
          || (captureData.rewards && (captureData.rewards.partial || (Array.isArray(captureData.rewards.items) && captureData.rewards.items.some(x => x == null))))
          || (captureData.inventory && (captureData.inventory.partial || (Array.isArray(captureData.inventory.items) && captureData.inventory.items.some(x => x == null))))
        );

        const applied = T.applyCaptureResult(templeState, currentPlan, captureData, {});
        if (applied && applied.error && !applied.needsReview) {
          captureError = applied.summary || `Could not read Vaal Temple Console (${applied.error}).`;
          if (imgObj && imgObj.url) URL.revokeObjectURL(imgObj.url);
          return;
        }
        const needsReview = Boolean((applied && applied.needsReview) || hasUncertain || hasConflicts || hasPartialTray);

        if (!needsReview && applied && applied.applied && applied.state) {
          if (imgObj && imgObj.url) URL.revokeObjectURL(imgObj.url);
          const nextSt = ensureOmenProps({
            ...applied.state,
            omen: templeState ? { ...(templeState.omen || {}) } : undefined
          });
          commitStateChange(nextSt, true);
          boardView = applied.openEncounter ? "current" : (nextSt.run ? "after_run" : "this_turn");
          if (applied.autoCompletedRun) justFinishedConsole = false;
          ctx.showToast((applied && applied.summary) || "Console screenshot synced & solved! (Click Undo to revert)");
        } else {
          pendingCapture = buildReviewSession(captureData, imgObj.img, imgObj.url);
          ctx.showToast((applied && applied.summary) || "Some tiles need a quick 1-click check — review crops below and click Apply & Solve.");
        }
      } catch (err) {
        captureError = `Screenshot scan failed: ${err && err.message ? err.message : String(err)}`;
        if (imgObj && imgObj.url) {
          try { URL.revokeObjectURL(imgObj.url); } catch (_) {}
        }
      } finally {
        captureBusy = false;
        render();
      }
    }

    function applyPendingCaptureReview() {
      if (!pendingCapture || !T || !templeState) return;
      const orig = pendingCapture.captureData;
      const patched = {
        ...orig,
        board: { ...(orig.board || {}) },
        uncertain: [],
        conflicts: {}
      };
      for (const [k, val] of Object.entries(pendingCapture.boardFixes)) {
        const i = Number(k);
        if (!val) patched.board[i] = null;
        else patched.board[i] = val === "path" ? { id: "path", t: 1, mask: 15 } : { id: val, t: 1, mask: 15 };
      }
      for (const [k, isConv] of Object.entries(pendingCapture.conflictFixes)) {
        const i = Number(k);
        if (isConv && patched.board[i] && patched.board[i].id === "path") {
          patched.board[i] = { ...patched.board[i], converted: true };
        }
      }
      if (orig.hand && Array.isArray(orig.hand.items)) {
        const items = orig.hand.items.map((it, idx) => {
          if (!Object.prototype.hasOwnProperty.call(pendingCapture.handFixes, idx)) return it;
          const v = pendingCapture.handFixes[idx];
          if (!v) return null;
          return v === "path" ? { id: "path", t: 1, mask: 15 } : { id: v, t: 1, mask: 15 };
        }).filter(Boolean);
        patched.hand = { ...orig.hand, partial: false, items };
      }
      if (orig.inventory && Array.isArray(orig.inventory.items)) {
        const items = orig.inventory.items.map((it, idx) => {
          if (!Object.prototype.hasOwnProperty.call(pendingCapture.invFixes, idx)) return it;
          return pendingCapture.invFixes[idx] || null;
        }).filter(Boolean);
        patched.inventory = { ...orig.inventory, partial: false, items };
      }
      if (orig.rewards && Array.isArray(orig.rewards.items)) {
        const items = orig.rewards.items.map((it, idx) => {
          if (!Object.prototype.hasOwnProperty.call(pendingCapture.rewardFixes, idx)) return it;
          const v = pendingCapture.rewardFixes[idx];
          return v ? { id: v, t: 1, mask: 15 } : null;
        }).filter(Boolean);
        patched.rewards = { ...orig.rewards, partial: false, items };
      }

      const choices = {
        forceApply: true,
        applyBoard: Boolean(patched.board),
        applyHand: Boolean(patched.hand),
        applyInventory: Boolean(patched.inventory)
      };
      const applied = T.applyCaptureResult(templeState, currentPlan, patched, choices);
      clearPendingCapture();
      if (applied && applied.applied && applied.state) {
        const nextSt = ensureOmenProps({
          ...applied.state,
          omen: templeState ? { ...(templeState.omen || {}) } : undefined
        });
        commitStateChange(nextSt, true);
        boardView = applied.openEncounter ? "current" : (nextSt.run ? "after_run" : "this_turn");
        if (applied.autoCompletedRun) justFinishedConsole = false;
        ctx.showToast((applied && applied.summary) || "Reviewed screenshot applied & solved!");
      } else {
        ctx.showToast((applied && applied.summary) || "Could not apply screenshot review — check tile selections.");
        render();
      }
    }

    async function readClipboardImageManual() {
      if (!navigator.clipboard || typeof navigator.clipboard.read !== "function") {
        ctx.showToast("Press Ctrl+V directly while this tab is open to paste your screenshot.");
        return;
      }
      try {
        const items = await navigator.clipboard.read();
        for (const item of items) {
          const imgType = (item.types || []).find((tp) => tp.startsWith("image/"));
          if (imgType) {
            const blob = await item.getType(imgType);
            await handleImageBlob(blob);
            return;
          }
        }
        ctx.showToast("No image found on clipboard — take a screenshot (Win+Shift+S) first.");
      } catch (_) {
        ctx.showToast("Clipboard read blocked — press Ctrl+V directly in this tab instead.");
      }
    }

    function handleGlobalPaste(ev) {
      if (!isActive) return;
      const tag = (ev.target && ev.target.tagName) ? ev.target.tagName.toUpperCase() : "";
      if (tag === "INPUT" || tag === "TEXTAREA") return;
      const cd = ev.clipboardData;
      if (!cd || !cd.items) return;
      for (let i = 0; i < cd.items.length; i++) {
        const it = cd.items[i];
        if (it && it.type && it.type.startsWith("image/")) {
          const blob = it.getAsFile();
          if (blob) {
            ev.preventDefault();
            handleImageBlob(blob);
            return;
          }
        }
      }
    }

    // -----------------------------------------------------------------------
    // Ancient Reliquary Unique Lookup
    // -----------------------------------------------------------------------
    async function runUniqueLookup(queryText) {
      const q = String(queryText || "").trim();
      uniqueQuery = q;
      if (!q) {
        uniqueMatches = [];
        uniqueError = "";
        render();
        return;
      }
      if (!ctx.isLocalBridge) {
        uniqueError = "Local Omen bridge offline — start desktop app to check Unique prices.";
        render();
        return;
      }
      uniqueLoading = true;
      uniqueError = "";
      render();
      try {
        const resp = await ctx.apiFetch(`/api/temple/lookup-unique?name=${encodeURIComponent(q)}`, { cache: "no-store" });
        const data = await resp.json().catch(() => null);
        if (data && data.ok) {
          uniqueMatches = Array.isArray(data.matches) ? data.matches : [];
          if (!uniqueMatches.length) uniqueError = `No PoE 2 uniques matched "${q}".`;
        } else {
          uniqueError = (data && data.error) || "Unique price lookup failed.";
          uniqueMatches = [];
        }
      } catch (e) {
        uniqueError = `Lookup error: ${e && e.message ? e.message : "offline"}`;
        uniqueMatches = [];
      } finally {
        uniqueLoading = false;
        render();
      }
    }

    // -----------------------------------------------------------------------
    // Derived Board View & Overlay Maps
    // -----------------------------------------------------------------------
    function getGoalModeKey(st) {
      if (!st) return "farm";
      if (st.custom) return "custom";
      if (st.rush) return "rush";
      if (st.smithies) return "smithies";
      return "farm";
    }

    function getStepMetaByTile() {
      const map = new Map();
      const steps = (currentGuide && Array.isArray(currentGuide.consoleSteps)) ? currentGuide.consoleSteps : [];
      steps.forEach((s, idx) => {
        const ti = Number.isInteger(s.tileIndex)
          ? s.tileIndex
          : (Number.isInteger(s.i) ? s.i : (Number.isInteger(s.tile) ? s.tile : parseCoordStr(s.coord || s.at)));
        if (ti >= 0 && ti < 81) {
          const rawKind = String(s.kind || s.type || "place").toLowerCase();
          const kind = rawKind === "uromoti" ? "place" : rawKind;
          const existing = map.get(ti) || { badges: [], kind };
          existing.badges.push(s.num != null ? s.num : (s.step != null ? s.step : (idx + 1)));
          if (kind === "upgrade" || kind === "protect" || kind === "lock" || kind === "place") {
            existing.kind = kind;
          }
          map.set(ti, existing);
        }
      });
      if (!map.size && currentPlan && Array.isArray(currentPlan.moves)) {
        currentPlan.moves.forEach((m, idx) => {
          if (Number.isInteger(m.i) && m.i >= 0 && m.i < 81) {
            map.set(m.i, { badges: [idx + 1], kind: "place" });
          }
        });
      }
      return map;
    }

    function solveActiveEncounter() {
      if (!T || !templeState || !templeState.encounter) return null;
      const enc = templeState.encounter;
      if (!enc.tiles || !enc.tiles.length || !enc.cards || !enc.cards.length) return null;
      try {
        if (typeof T.planEncounter === "function") return T.planEncounter(templeState);
        if (typeof T.encounterPlan === "function") {
          return T.encounterPlan(templeState.board, enc, templeState.atlasReady, templeState.rush);
        }
      } catch (_) {}
      return null;
    }

    function computeBoardDisplay() {
      const baseBoard = (templeState && Array.isArray(templeState.board)) ? templeState.board : new Array(81).fill(null);
      const stepMap = getStepMetaByTile();
      const overlay = {
        stepMap,
        upgradeSet: new Set(),
        protectSet: new Set(),
        atRiskSet: new Set(),
        lostSet: new Set(),
        futureGhostSet: new Set(),
        encounterSlotSet: new Set(),
        encounterPickMap: new Map(),
        encounterOptMap: new Map()
      };

      // Mark encounter tiles if Architect Console / Altar encounter is open
      let activeEncPlan = null;
      if (templeState && templeState.encounter) {
        const enc = templeState.encounter;
        if (Array.isArray(enc.tiles)) enc.tiles.forEach((i) => overlay.encounterSlotSet.add(i));
        activeEncPlan = solveActiveEncounter();
        if (activeEncPlan && Array.isArray(activeEncPlan.moves)) {
          activeEncPlan.moves.forEach((m, idx) => {
            if (Number.isInteger(m.i)) overlay.encounterPickMap.set(m.i, { num: idx + 1, card: m.card, optional: m.optional === true });
          });
        }
        if (activeEncPlan && Array.isArray(activeEncPlan.optional)) {
          activeEncPlan.optional.forEach((m) => {
            if (Number.isInteger(m.i) && !overlay.encounterPickMap.has(m.i) && !overlay.encounterOptMap.has(m.i)) {
              overlay.encounterOptMap.set(m.i, { card: m.card });
            }
          });
        }
      }

      // Custom Layout Builder mode
      if (customBuilderOn && T && templeState) {
        let cells = Array.from({ length: 81 }, (_, i) => (i === ENTRANCE_IDX ? "path" : null));
        if (templeState.layout && typeof T.readCode === "function") {
          const dec = T.readCode(templeState.layout);
          if (dec && Array.isArray(dec.cells)) cells = dec.cells;
        }
        const cap = (templeState.atlasReady || templeState.progress) ? 4 : 3;
        const b = (typeof T.layoutBoard === "function") ? T.layoutBoard(cells, cap) : cells.map(id => (id ? { id, t: 1, mask: 15 } : null));
        if (typeof T.openTiles === "function") {
          try {
            const open = T.openTiles(cells, customBuilderRoom);
            if (open && typeof open.forEach === "function") open.forEach((i) => overlay.futureGhostSet.add(i));
          } catch (_) {}
        }
        return { board: b, overlay, customCells: cells };
      }

      // Plan upgrade / lock highlights
      if (currentPlan && Array.isArray(currentPlan.spend) && templeState && Array.isArray(templeState.inventory)) {
        for (const sp of currentPlan.spend) {
          const item = templeState.inventory[sp.n];
          if (item === "upgrade" && Number.isInteger(sp.i)) overlay.upgradeSet.add(sp.i);
          if (item === "lock" && Number.isInteger(sp.i)) overlay.protectSet.add(sp.i);
        }
      }

      if (boardView === "current") {
        const encPreview = (templeState && templeState.encounter && activeEncPlan && Array.isArray(activeEncPlan.board))
          ? activeEncPlan.board
          : baseBoard;
        return { board: encPreview, overlay };
      }

      if (boardView === "after_run") {
        const turnBoard = (currentPlan && Array.isArray(currentPlan.board)) ? currentPlan.board : baseBoard;
        if (T && typeof T.runLayout === "function") {
          const runObj = (templeState && templeState.run)
            ? templeState.run
            : (typeof T.beginRun === "function" ? T.beginRun(turnBoard, templeState || {}) : null);
          if (runObj) {
            const rl = T.runLayout({ ...(templeState || {}), board: templeState && templeState.run ? baseBoard : turnBoard, run: runObj });
            const nextB = rl && Array.isArray(rl.board) ? rl.board : turnBoard;
            const refB = (templeState && templeState.run) ? baseBoard : turnBoard;
            if (rl && Array.isArray(rl.changes)) {
              rl.changes.forEach((i) => {
                if (!nextB[i] || (refB[i] && nextB[i].id !== refB[i].id)) overlay.lostSet.add(i);
                else overlay.atRiskSet.add(i);
              });
            }
            if (rl && Array.isArray(rl.spies)) rl.spies.forEach((i) => overlay.atRiskSet.add(i));
            return { board: nextB, overlay, runInfo: rl };
          }
        }
        return { board: turnBoard, overlay };
      }

      if (boardView === "future") {
        if (templeState && templeState.custom && templeState.layout && T && typeof T.readCode === "function" && typeof T.layoutBoard === "function") {
          const dec = T.readCode(templeState.layout);
          if (dec && Array.isArray(dec.cells)) {
            const cap = (templeState.atlasReady || templeState.progress) ? 4 : 3;
            const targetB = T.layoutBoard(dec.cells, cap);
            for (let i = 0; i < 81; i++) {
              if (targetB[i] && !baseBoard[i]) overlay.futureGhostSet.add(i);
            }
            return { board: targetB, overlay };
          }
        }
        if (templeState && templeState.rush && currentBossRoute && Array.isArray(currentBossRoute.tiles) && currentBossRoute.tiles.length) {
          const routeB = ((currentPlan && currentPlan.board) || baseBoard).slice();
          currentBossRoute.tiles.forEach((i) => {
            if (!routeB[i]) overlay.futureGhostSet.add(i);
          });
          return { board: routeB, overlay };
        }
        if (currentFuture && Array.isArray(currentFuture.board)) {
          for (let i = 0; i < 81; i++) {
            if (currentFuture.board[i] && !baseBoard[i]) overlay.futureGhostSet.add(i);
          }
          return { board: currentFuture.board, overlay };
        }
      }

      // Default: "this_turn"
      if (templeState && templeState.encounter && activeEncPlan && Array.isArray(activeEncPlan.board)) {
        return { board: activeEncPlan.board, overlay };
      }
      const turnBoard = (currentPlan && Array.isArray(currentPlan.board)) ? currentPlan.board : baseBoard;
      return { board: turnBoard, overlay };
    }

    // -----------------------------------------------------------------------
    // HTML Renderers
    // -----------------------------------------------------------------------
    function renderClientBanner() {
      const ct = economyData && economyData.clientTemple;
      if (!ct || (!ct.inTemple && !ct.recentlyFinishedTemple)) return "";
      if (ct.inTemple) {
        return `<div class="temple-client-banner">
          <div class="temple-client-banner-main">
            ${ctx.ico("temple")}
            <span><b>Inside Atziri's Temple</b> (${ctx.escHtml(ct.lastZone || "Atziri's Temple")}) — follow the Run Checklist on the right. Paste Xipocado's Console (<b>Ctrl+V</b>) if you kill the Architect, or close the Temple when done.</span>
          </div>
          <span class="pill pill-green pill-xs">Live Client.txt</span>
        </div>`;
      }
      return `<div class="temple-client-banner">
        <div class="temple-client-banner-main">
          ${ctx.ico("camera")}
          <span>Returned from Atziri's Temple — <b>Close the Temple</b> in-game so rooms collapse &amp; your new hand deals, then screenshot the Console &amp; press <b>Ctrl+V</b> here!</span>
        </div>
        <button id="templeBannerPasteBtn" type="button" class="btn btn-sm btn-brass">Paste Console (Ctrl+V)</button>
      </div>`;
    }

    function renderGoalAndSettingsHeader() {
      const st = templeState || {};
      const goalKey = getGoalModeKey(st);
      const infuserBadge = getInfuserPriceBadge();
      const omen = (st.omen && typeof st.omen === "object") ? st.omen : {};
      const atlasMax = Boolean(st.atlasReady);
      const cycleStage = st.encounter ? 2 : (st.run ? 2 : 1);
      const showSettings = settingsOpen || goalKey === "custom";

      return `<div id="templeDropzone" class="card temple-command-bar">
        <div class="temple-cmd-row">
          <div class="temple-cmd-left">
            <span class="temple-title-ico">${ctx.ico("temple")}</span>
            <span class="card-title" style="font-size:13.5px;">Vaal Temple</span>
            <span class="pill pill-xs num">Turn ${Number(st.turn || 1)}</span>
            <div class="temple-cycle-pills" aria-label="In-Game Temple Loop">
              <span class="temple-cycle-step ${cycleStage === 1 ? "is-now" : "is-done"}">1. Console</span>
              <span class="temple-cycle-arrow">→</span>
              <span class="temple-cycle-step ${cycleStage === 2 ? "is-now" : ""}">${st.encounter ? "2. Boss Rewards" : "2. Run Temple"}</span>
              <span class="temple-cycle-arrow">→</span>
              <span class="temple-cycle-step">3. Close &amp; Paste</span>
            </div>
          </div>

          <div class="temple-cmd-mid">
            <div class="seg-group" role="radiogroup" aria-label="Vaal Temple Goal">
              <button type="button" class="seg-btn ${goalKey === "farm" ? "active" : ""}" data-temple-goal="farm" title="Snake chain ON — grows high-tier rooms for maximum currency &amp; drops">Loot Farm</button>
              <button type="button" class="seg-btn ${goalKey === "smithies" ? "active" : ""}" data-temple-goal="smithies" title="Prioritizes T3/T4 Smithies for Vaal Infuser sales">Infusers${infuserBadge ? ` (${ctx.escHtml(infuserBadge)})` : ""}</button>
              <button type="button" class="seg-btn ${goalKey === "rush" ? "active" : ""}" data-temple-goal="rush" title="Fastest path to Architect &amp; Atziri for Atlas pts &amp; Lineage Gems">Boss Rush</button>
              <button type="button" class="seg-btn ${goalKey === "custom" ? "active" : ""}" data-temple-goal="custom" title="Paste a TS1 code or paint a custom room layout">Custom</button>
            </div>
          </div>

          <div class="temple-cmd-right">
            <input id="templeFileInput" type="file" accept="image/*" style="display:none;" />
            <button id="templePasteClipBtn" type="button" class="btn btn-sm btn-brass" ${captureBusy ? "disabled" : ""} title="Paste Temple Console screenshot from clipboard (or press Ctrl+V anywhere in this tab)">${ctx.ico("camera")} ${captureBusy ? "Reading..." : "Paste (Ctrl+V)"}</button>
            <button id="templeChooseImgBtn" type="button" class="btn btn-sm btn-ghost" ${captureBusy ? "disabled" : ""} title="Upload a saved screenshot image">Upload</button>
            <button id="templeDemoBtn" type="button" class="btn btn-sm btn-ghost" title="Load a sample mid-run Temple to test">Sample</button>
            <button id="templeUndoBtn" type="button" class="btn btn-sm btn-ghost" ${undoSnapshot ? "" : "disabled"} title="Undo last change">Undo</button>
            <button id="templeSettingsToggleBtn" type="button" class="btn btn-sm ${showSettings ? "btn-blue" : "btn-ghost"}" aria-expanded="${showSettings}" title="Atlas T3/T4, Riches, Biome, Area Level &amp; Reset">${ctx.ico("gear")} ${atlasMax ? "T4" : "T3"} ▾</button>
          </div>
        </div>

        ${showSettings ? `
          <div class="temple-settings-drawer">
            ${goalKey === "custom" ? `
              <div class="temple-custom-bar">
                <input id="templeCustomCodeInput" type="text" value="${ctx.escHtml(customCodeDraft || st.layout || "")}" placeholder="Paste TS1... layout code here" aria-label="Custom TS1 Layout Code" />
                <button id="templeLoadCodeBtn" type="button" class="btn btn-sm btn-brass">Load Code</button>
                <button id="templeCopyCodeBtn" type="button" class="btn btn-sm btn-ghost" ${st.layout ? "" : "disabled"}>Copy Code</button>
                <button id="templeToggleBuilderBtn" type="button" class="btn btn-sm ${customBuilderOn ? "btn-amethyst" : ""}">${customBuilderOn ? "Paint Mode: ON" : "Paint Mode: OFF"}</button>
                ${customCodeError ? `<span style="color:var(--crimson-bright);font-size:11px;width:100%;">${ctx.ico("warn")} ${ctx.escHtml(customCodeError)}</span>` : ""}
              </div>
              ${customBuilderOn ? `
                <div class="temple-settings-row" style="padding-top:4px;border-top:none;">
                  <span class="temple-setting-lbl">Paint Room:</span>
                  <select id="templeBuilderRoomSel" class="temple-select" aria-label="Select room to paint into layout">
                    ${["path", "garrison", "commander", "armoury", "smithy", "spymaster", "synth", "surgeon", "golem", "alchemy", "thaumaturge", "corruption", "sacrifice", "generator", "vault", "architect"].map(id => `<option value="${id}" ${customBuilderRoom === id ? "selected" : ""}>${ctx.escHtml(roomName(id))}</option>`).join("")}
                  </select>
                  <span class="dim" style="font-size:11px;">Click highlighted empty tiles on the board to add · click existing tiles to remove.</span>
                </div>
              ` : ""}
            ` : ""}

            <div class="temple-settings-row" style="border-top:none;padding-top:0;">
              <div class="temple-setting-group">
                <span class="temple-setting-lbl">Atlas:</span>
                <div class="seg-group" role="group" aria-label="Atlas Progress">
                  <button type="button" class="seg-btn ${!atlasMax ? "active" : ""}" data-temple-atlas="0" title="Still earning Incursion Atlas points (< 36/36): Tier III cap">Earning (&lt;36)</button>
                  <button type="button" class="seg-btn ${atlasMax ? "active" : ""}" data-temple-atlas="1" title="Maxed 36/36 Atlas: Tier IV + 15% retention">Maxed (36/36 · T4)</button>
                </div>
              </div>

              <label class="temple-check-chip" title="Riches of the Empire Atlas notable (+15% Temple Currency drops)">
                <input id="templeRichesChk" type="checkbox" ${omen.richesOfTheEmpire ? "checked" : ""} />
                <span>Riches (+15%)</span>
              </label>

              <label class="temple-check-chip" title="Protected Treasures Atlas notable (+50% Vault &amp; restricted room rewards)">
                <input id="templeProtectedChk" type="checkbox" ${omen.protectedTreasures ? "checked" : ""} />
                <span>Protected (+50% Vaults)</span>
              </label>

              <div class="temple-setting-group">
                <span class="temple-setting-lbl">Biome:</span>
                <select id="templeBiomeSel" class="temple-select" aria-label="Preferred Terraforming Biome">
                  ${BIOME_CHOICES.map(b => `<option value="${ctx.escHtml(b.id)}" ${(omen.preferredBiome || "") === b.id ? "selected" : ""}>${ctx.escHtml(b.label)}</option>`).join("")}
                </select>
              </div>

              <div class="temple-setting-group">
                <span class="temple-setting-lbl">Area:</span>
                <select id="templeAreaSel" class="temple-select" aria-label="Temple Area Level Tier">
                  ${AREA_CHOICES.map(a => `<option value="${ctx.escHtml(a.id)}" ${(omen.areaTier || "75+") === a.id ? "selected" : ""}>${ctx.escHtml(a.label)}</option>`).join("")}
                </select>
              </div>

              <button id="templeResetBtn" type="button" class="btn btn-sm btn-ghost" style="margin-left:auto;color:var(--crimson-bright);" title="Reset temple to blank entrance (click twice to confirm)">Reset Temple</button>
            </div>
          </div>
        ` : ""}
      </div>
      ${captureError ? `<div class="omen-inline-err"><span>${ctx.ico("warn")} ${ctx.escHtml(captureError)}</span></div>` : ""}`;
    }

    function renderDropzone() {
      return "";
    }

    function renderReviewPanel() {
      if (!pendingCapture) return "";
      const allRooms = T && T.rooms ? Object.keys(T.rooms).filter(id => id !== "sacrificial") : [];
      const offeredRooms = (T && Array.isArray(T.offered)) ? T.offered : allRooms;
      const restrictedRooms = (T && Array.isArray(T.restricted)) ? T.restricted : allRooms;
      const medItems = T
        ? [
            ...Object.keys(T.medallions || {}).filter(k => k !== "add"),
            ...((T.medallionRooms || []).map(id => `add:${id}`))
          ]
        : ["lock", "upgrade", "reroll", "extra", "reward", "waystone"];

      const slots = [];
      for (const [k, val] of Object.entries(pendingCapture.boardFixes)) {
        const i = Number(k);
        const crop = pendingCapture.crops[`board:${i}`] || "";
        slots.push(`<div class="temple-review-slot">
          <div style="display:flex;justify-content:space-between;align-items:center;">
            <b class="num" style="color:var(--gold-bright);">Tile ${ctx.escHtml(fmtCoord(i))}</b>
            <span class="pill pill-amber pill-xs">Board</span>
          </div>
          ${crop ? `<img class="temple-review-crop" src="${crop}" alt="Crop ${ctx.escHtml(fmtCoord(i))}" />` : ""}
          <select class="temple-rev-board" data-rev-idx="${i}" aria-label="Tile ${ctx.escHtml(fmtCoord(i))}">
            <option value="" ${!val ? "selected" : ""}>Empty Tile</option>
            ${allRooms.map(id => `<option value="${ctx.escHtml(id)}" ${val === id ? "selected" : ""}>${ctx.escHtml(roomName(id))}</option>`).join("")}
          </select>
        </div>`);
      }
      for (const [k, isConv] of Object.entries(pendingCapture.conflictFixes)) {
        const i = Number(k);
        const crop = pendingCapture.crops[`conflict:${i}`] || "";
        slots.push(`<div class="temple-review-slot">
          <div style="display:flex;justify-content:space-between;align-items:center;">
            <b class="num" style="color:var(--gold-bright);">Path ${ctx.escHtml(fmtCoord(i))}</b>
            <span class="pill pill-red pill-xs">Path Conflict</span>
          </div>
          ${crop ? `<img class="temple-review-crop" src="${crop}" alt="Conflict ${ctx.escHtml(fmtCoord(i))}" />` : ""}
          <label class="temple-check-chip" style="justify-content:center;">
            <input type="checkbox" class="temple-rev-conflict" data-rev-idx="${i}" ${isConv ? "checked" : ""} />
            <span>Used to be a room</span>
          </label>
        </div>`);
      }
      for (const [k, val] of Object.entries(pendingCapture.handFixes)) {
        const idx = Number(k);
        const crop = pendingCapture.crops[`hand:${idx}`] || "";
        slots.push(`<div class="temple-review-slot">
          <div style="display:flex;justify-content:space-between;align-items:center;">
            <b class="num">Hand #${idx + 1}</b>
            <span class="pill pill-blue pill-xs">Card</span>
          </div>
          ${crop ? `<img class="temple-review-crop" src="${crop}" alt="Hand card ${idx + 1}" />` : ""}
          <select class="temple-rev-hand" data-rev-idx="${idx}" aria-label="Hand Card ${idx + 1}">
            <option value="" ${!val ? "selected" : ""}>Skip / Empty</option>
            ${offeredRooms.map(id => `<option value="${ctx.escHtml(id)}" ${val === id ? "selected" : ""}>${ctx.escHtml(roomName(id))}</option>`).join("")}
          </select>
        </div>`);
      }
      for (const [k, val] of Object.entries(pendingCapture.rewardFixes)) {
        const idx = Number(k);
        const crop = pendingCapture.crops[`reward:${idx}`] || "";
        slots.push(`<div class="temple-review-slot">
          <div style="display:flex;justify-content:space-between;align-items:center;">
            <b class="num">Reward #${idx + 1}</b>
            <span class="pill pill-violet pill-xs">Architect</span>
          </div>
          ${crop ? `<img class="temple-review-crop" src="${crop}" alt="Reward card ${idx + 1}" />` : ""}
          <select class="temple-rev-reward" data-rev-idx="${idx}" aria-label="Reward Card ${idx + 1}">
            <option value="" ${!val ? "selected" : ""}>Skip / Empty</option>
            ${restrictedRooms.map(id => `<option value="${ctx.escHtml(id)}" ${val === id ? "selected" : ""}>${ctx.escHtml(roomName(id))}</option>`).join("")}
          </select>
        </div>`);
      }
      for (const [k, val] of Object.entries(pendingCapture.invFixes)) {
        const idx = Number(k);
        const crop = pendingCapture.crops[`inv:${idx}`] || "";
        slots.push(`<div class="temple-review-slot">
          <div style="display:flex;justify-content:space-between;align-items:center;">
            <b class="num">Medallion #${idx + 1}</b>
            <span class="pill pill-amber pill-xs">Bag</span>
          </div>
          ${crop ? `<img class="temple-review-crop" src="${crop}" alt="Medallion ${idx + 1}" />` : ""}
          <select class="temple-rev-inv" data-rev-idx="${idx}" aria-label="Medallion ${idx + 1}">
            <option value="" ${!val ? "selected" : ""}>Empty Slot</option>
            ${medItems.map(mk => `<option value="${ctx.escHtml(mk)}" ${val === mk ? "selected" : ""}>${ctx.escHtml(plainMedallionLabel(mk))}</option>`).join("")}
          </select>
        </div>`);
      }

      return `<div class="card temple-review-card">
        <div class="card-hdr" style="margin-bottom:6px;padding-bottom:8px;">
          <div class="hdr-left">
            <span class="card-title">${ctx.ico("warn")} Quick Visual Verification (${slots.length} slot${slots.length === 1 ? "" : "s"})</span>
            <span class="dim" style="font-size:11px;">Confirm the zoomed 140x140 crops below, then click Apply &amp; Solve.</span>
          </div>
          <div class="hdr-actions">
            <button id="templeReviewApplyBtn" type="button" class="btn btn-sm btn-brass">Apply &amp; Solve</button>
            <button id="templeReviewCancelBtn" type="button" class="btn btn-sm btn-ghost">Cancel</button>
          </div>
        </div>
        ${slots.length
          ? `<div class="temple-review-grid">${slots.join("")}</div>`
          : `<div class="muted" style="font-size:11.5px;">Screenshot parsed with a partial tray — click Apply &amp; Solve to merge what was recognized.</div>`
        }
      </div>`;
    }

    function renderBoardColumn() {
      const { board, overlay } = computeBoardDisplay();
      const cellsHtml = [];

      for (let i = 0; i < 81; i++) {
        const c = board[i];
        const coordLabel = fmtCoord(i);
        const stepInfo = (boardView === "this_turn" && !customBuilderOn) ? overlay.stepMap.get(i) : null;
        const encPick = overlay.encounterPickMap.get(i);
        const encOpt = overlay.encounterOptMap.get(i);
        const classes = ["temple-cell"];

        if (!c) classes.push("is-empty");
        if (i === ENTRANCE_IDX) classes.push("is-entrance");
        if (i === ATZIRI_IDX) classes.push("is-door");
        if (c && c.id === "architect") classes.push("is-architect");
        if (c && c.id === "path" && c.converted) classes.push("is-was-room");
        if (selectedTileIdx === i) classes.push("is-selected");
        if (highlightedTileIdx === i) classes.push("is-highlighted");
        if (stepInfo && stepInfo.kind === "place") classes.push("is-placed");
        if (overlay.upgradeSet.has(i) || (stepInfo && stepInfo.kind === "upgrade")) classes.push("is-upgrade");
        if (overlay.protectSet.has(i) || (stepInfo && (stepInfo.kind === "protect" || stepInfo.kind === "lock"))) classes.push("is-protect");
        if (overlay.atRiskSet.has(i)) classes.push("is-at-risk");
        if (overlay.lostSet.has(i)) classes.push("is-lost");
        if (overlay.futureGhostSet.has(i)) classes.push("is-future-ghost");
        if (overlay.encounterSlotSet.has(i)) classes.push("is-placed");

        let inner = "";
        if (c && c.id === "path") {
          const m = Number(c.mask || 15);
          inner += `<div class="temple-path-arms" aria-hidden="true">
            ${(m & 1) ? '<span class="temple-path-arm dir-n"></span>' : ""}
            ${(m & 2) ? '<span class="temple-path-arm dir-e"></span>' : ""}
            ${(m & 4) ? '<span class="temple-path-arm dir-s"></span>' : ""}
            ${(m & 8) ? '<span class="temple-path-arm dir-w"></span>' : ""}
            <span class="temple-path-hub"></span>
          </div>`;
        } else if (c && c.id) {
          inner += renderSafeImg(resolveTileImgUrl(c.id), "temple-tile-img", shortTileAbbr(c.id));
        } else {
          inner += `<span class="temple-cell-coord-hint">${ctx.escHtml(coordLabel)}</span>`;
        }

        if (encPick) {
          inner += `<span class="temple-step-badge" title="Place ${ctx.escHtml(roomName(encPick.card && encPick.card.id))}">R${encPick.num}</span>`;
        } else if (encOpt) {
          inner += `<span class="temple-step-badge is-opt" title="Optional safe slot for ${ctx.escHtml(roomName(encOpt.card && encOpt.card.id))}">OPT</span>`;
        } else if (stepInfo && stepInfo.badges.length) {
          inner += `<span class="temple-step-badge">${ctx.escHtml(stepInfo.badges.join("+"))}</span>`;
        }

        if (c && c.locked) {
          inner += `<span class="temple-lock-badge" title="Protected with Juatalotli">${ctx.ico("shield")}</span>`;
        }

        if (c && c.id && c.id !== "path" && roomMaxTier(c.id) > 1 && c.t > 0) {
          inner += `<span class="temple-tier-badge ${c.upgraded ? "is-quip" : ""}" title="Tier ${c.t}${c.upgraded ? " (Quipolatl upgraded)" : ""}">${ctx.escHtml(romanTier(c.t))}</span>`;
        }

        if (overlay.lostSet.has(i)) {
          inner += `<span class="temple-risk-tag">LOST</span>`;
        } else if (overlay.atRiskSet.has(i)) {
          inner += `<span class="temple-risk-tag">RISK</span>`;
        } else if (i === ENTRANCE_IDX) {
          inner += `<span class="temple-special-label">IN</span>`;
        } else if (i === ATZIRI_IDX && !c) {
          inner += `<span class="temple-door-hint">DOOR</span>`;
        }

        const titleParts = [coordLabel];
        if (c && c.id) {
          titleParts.push(roomName(c.id));
          if (roomMaxTier(c.id) > 1 && c.t) titleParts.push(`Tier ${romanTier(c.t)}`);
          if (c.id === "path") titleParts.push(`Exits: ${formatMaskShort(c.mask)}`);
          if (c.locked) titleParts.push("Protected");
          if (c.upgraded) titleParts.push("Quipolatl +1");
          if (c.converted) titleParts.push("Used to be a room");
          if (i === ATZIRI_IDX) titleParts.push("Connected to Atziri's Chamber");
        } else if (i === ATZIRI_IDX) {
          titleParts.push("Doorstep to Atziri's Chamber (Empty · buildable)");
        } else {
          titleParts.push("Empty");
        }

        cellsHtml.push(`<button type="button" class="${classes.join(" ")}" data-temple-cell="${i}" title="${ctx.escHtml(titleParts.join(" · "))}" aria-label="${ctx.escHtml(titleParts.join(" "))}">${inner}</button>`);
      }

      const isDiamond = boardOrientation === "diamond";
      const atziriDoorOccupied = Boolean(board[ATZIRI_IDX]);
      const detachedNodesHtml = `
        <button type="button" class="temple-detached-node is-atziri ${atziriDoorOccupied ? "is-linked" : ""}" data-temple-focus="${ATZIRI_IDX}" title="Atziri's Chamber (standalone node outside the 9x9 grid — place a room/path on doorstep E1 + Royal Access to unlock)" aria-label="Atziri's Chamber outside E1">
          <span class="temple-detached-bridge" aria-hidden="true"></span>
          <span class="temple-detached-inner">
            ${renderSafeImg(resolveTileImgUrl("atziri"), "temple-detached-img", "ATZ")}
            <span class="temple-detached-lbl">ATZIRI</span>
          </span>
        </button>
        <button type="button" class="temple-detached-node is-entrance is-linked" data-temple-focus="${ENTRANCE_IDX}" title="Temple Entrance (standalone platform outside the 9x9 grid, connected to E9)" aria-label="Temple Entrance outside E9">
          <span class="temple-detached-bridge" aria-hidden="true"></span>
          <span class="temple-detached-inner">
            <span class="temple-entrance-sigil" aria-hidden="true">${ctx.ico("temple")}</span>
            <span class="temple-detached-lbl">ENTRANCE</span>
          </span>
        </button>
      `;

      return `<div class="card temple-board-card">
        <div class="temple-board-toolbar">
          <div class="seg-group" id="templeBoardViews" role="tablist" aria-label="Temple Board View">
            <button type="button" class="seg-btn ${boardView === "this_turn" ? "active" : ""}" data-temple-view="this_turn">Plan</button>
            <button type="button" class="seg-btn ${boardView === "current" ? "active" : ""}" data-temple-view="current">Current</button>
            <button type="button" class="seg-btn ${boardView === "after_run" ? "active" : ""}" data-temple-view="after_run">Collapse Risk</button>
            <button type="button" class="seg-btn ${boardView === "future" ? "active" : ""}" data-temple-view="future">Future</button>
          </div>
          <div style="display:flex;align-items:center;gap:6px;">
            ${solving ? `<span class="pill pill-amber pill-xs">Solving...</span>` : ""}
            <div class="seg-group" role="group" aria-label="Board Orientation">
              <button type="button" class="seg-btn ${isDiamond ? "active" : ""}" data-temple-orient="diamond" title="Exact 45-deg PoE 2 in-game Console diamond (Atziri Chamber outside NE edge, Entrance outside SW edge)">Diamond</button>
              <button type="button" class="seg-btn ${!isDiamond ? "active" : ""}" data-temple-orient="square" title="Upright A-I / 1-9 spreadsheet grid">Square</button>
            </div>
          </div>
        </div>

        ${isDiamond ? `
          <div class="temple-diamond-stage">
            <div id="templeBoardGrid" class="temple-grid is-diamond">${cellsHtml.join("")}${detachedNodesHtml}</div>
          </div>
        ` : `
          <div class="temple-board-frame is-with-detached">
            <div class="temple-col-labels">${COLS.split("").map(ch => `<span>${ch}</span>`).join("")}</div>
            <div class="temple-row-labels">${Array.from({ length: 9 }, (_, r) => `<span>${r + 1}</span>`).join("")}</div>
            <div id="templeBoardGrid" class="temple-grid">${cellsHtml.join("")}${detachedNodesHtml}</div>
          </div>
        `}

        <div class="temple-board-legend">
          <span class="temple-leg-item"><span class="temple-leg-swatch" style="background:var(--gold-bright);"></span>1-N Place</span>
          <span class="temple-leg-item"><span class="temple-leg-swatch" style="background:var(--cyan-bright);"></span>Upgrade</span>
          <span class="temple-leg-item"><span class="temple-leg-swatch" style="background:var(--sage-bright);"></span>Protect</span>
          <span class="temple-leg-item"><span class="temple-leg-swatch" style="background:var(--crimson);"></span>Collapse Risk</span>
          <span class="temple-leg-item"><span class="temple-leg-swatch" style="background:var(--violet);"></span>Atziri</span>
        </div>

        ${renderHandAndBagStrip()}
        ${renderTileInspector(board)}
      </div>`;
    }

    function renderHandAndBagStrip() {
      const st = templeState || {};
      const hand = Array.isArray(st.hand) ? st.hand : [];
      const inv = Array.isArray(st.inventory) ? st.inventory : [];
      const placedHandSteps = new Map();
      if (currentPlan && Array.isArray(currentPlan.moves) && Array.isArray(currentPlan.cards)) {
        currentPlan.moves.forEach((m, idx) => {
          const card = currentPlan.cards[m.index];
          if (card && !card.source && Number.isInteger(m.index)) {
            placedHandSteps.set(m.index, { step: idx + 1, coord: fmtCoord(m.i), tileIndex: m.i });
          }
        });
      }
      const spentMedIdx = new Set(
        (currentPlan && Array.isArray(currentPlan.spend)) ? currentPlan.spend.map(s => s.n) : []
      );

      const handHtml = hand.length
        ? hand.map((c, idx) => {
            const p = placedHandSteps.get(idx);
            const img = c.id !== "path" ? resolveTileImgUrl(c.id) : "";
            const label = c.id === "path" ? `Path ${formatMaskShort(c.mask)}` : roomName(c.id);
            return `<span class="temple-hand-pill ${p ? "is-used" : "is-skip"}" ${p ? `data-temple-focus="${p.tileIndex}"` : ""} title="${ctx.escHtml(p ? `Step ${p.step}: Place at ${p.coord}` : "Not placed this turn")}">
              ${img ? renderSafeImg(img, "temple-mini-ico", shortTileAbbr(c.id)) : ""}
              <span>${ctx.escHtml(label)}</span>
              ${p ? `<b class="temple-hand-step num">#${p.step} ${ctx.escHtml(p.coord)}</b>` : `<span class="dim" style="font-size:9.5px;">skip</span>`}
              <button type="button" class="temple-rem-hand" data-hand-idx="${idx}" aria-label="Remove hand card">×</button>
            </span>`;
          }).join("")
        : `<span class="dim" style="font-size:11px;">No hand cards loaded — paste Console screenshot (Ctrl+V) or click Edit Hand.</span>`;

      const medHtml = inv.length
        ? inv.map((mk, idx) => {
            const img = resolveMedallionImgUrl(mk);
            const used = spentMedIdx.has(idx);
            const shortLbl = mk.startsWith("add:") ? `+${roomName(mk.slice(4))}` : ((T && T.PLAIN_MEDALLION_MAP && T.PLAIN_MEDALLION_MAP[mk] && T.PLAIN_MEDALLION_MAP[mk].shortLabel) || plainMedallionLabel(mk));
            return `<span class="temple-hand-pill ${used ? "is-med-used" : ""}" title="${ctx.escHtml(plainMedallionLabel(mk))}">
              ${img ? renderSafeImg(img, "temple-mini-ico", "MED") : ""}
              <span>${ctx.escHtml(shortLbl)}</span>
              ${used ? `<b class="temple-hand-step" style="color:var(--cyan-bright);">use</b>` : ""}
              <button type="button" class="temple-rem-inv" data-inv-idx="${idx}" aria-label="Remove medallion">×</button>
            </span>`;
          }).join("")
        : `<span class="dim" style="font-size:10.5px;">Empty</span>`;

      return `<div class="temple-hand-strip">
        <div class="temple-hand-strip-hdr">
          <span class="temple-setting-lbl">Dealt Hand (${hand.length}) &amp; Medallions (${inv.length}/6)</span>
          <button id="templeOpenManualBtn" type="button" class="btn btn-sm btn-ghost" style="padding:1px 7px;font-size:10.5px;">+ Edit Hand / Bag</button>
        </div>
        <div class="temple-hand-row">${handHtml}</div>
        <div class="temple-hand-row" style="margin-top:4px;padding-top:4px;border-top:1px dashed rgba(255,255,255,0.06);">
          <span class="temple-setting-lbl" style="font-size:9.5px;margin-right:2px;">Bag:</span>
          ${medHtml}
        </div>
      </div>`;
    }

    function renderTileInspector(displayBoard) {
      if (selectedTileIdx == null || selectedTileIdx < 0 || selectedTileIdx >= 81) return "";
      const i = selectedTileIdx;
      const c = displayBoard[i];
      const baseCell = templeState && templeState.board ? templeState.board[i] : null;
      const activeCell = c || baseCell;
      const id = activeCell && activeCell.id ? activeCell.id : "";
      const coordLabel = fmtCoord(i);
      const roomMeta = (T && T.rooms && id) ? T.rooms[id] : null;
      const benchInfo = (T && T.ROOM_BENCH_GUIDE && id) ? T.ROOM_BENCH_GUIDE[id] : null;
      const econ = getRoomEconomy(id);
      const priceStr = econ ? formatPrice(econ.estEx, econ.estDiv) : "";
      const activeTier = Number((activeCell && activeCell.t) || 1);
      const minBenchTier = (benchInfo && benchInfo.minTier) || 1;
      const benchActiveHere = Boolean(benchInfo && activeTier >= minBenchTier);
      const benchDestroys = Boolean(
        (benchActiveHere && benchInfo.dangerAction)
        || (benchActiveHere && (benchInfo.destroysRoom || benchInfo.destroys || benchInfo.danger))
        || (!benchInfo && econ && econ.destabilisesOnUse)
      );
      const safeNote = (benchInfo && (activeTier >= minBenchTier || !benchInfo.safeBossTier)) ? (benchInfo.safeAction || "") : "";
      const dangerNote = (benchActiveHere && benchInfo.dangerAction) ? benchInfo.dangerAction : "";
      const pathHint = id === "path"
        ? `Exits: ${formatMaskShort(activeCell.mask)} (${formatMaskLong(activeCell.mask)}). PoE 2's in-game diamond is rotated 45 deg: Grid Up = NE, Right = SE, Down = SW, Left = NW.`
        : "";
      const fallbackRule = pathHint
        || (roomMeta && roomMeta.description)
        || (econ && econ.benchNote)
        || (i === ATZIRI_IDX ? "Atziri's Chamber entrance. Connect a Royal Access Chamber only when you can also reach E1." : "Empty sanctuary cell. Choose a room below to edit manually.");

      const upgradesList = (roomMeta && Array.isArray(roomMeta.upgrades) && roomMeta.upgrades.length)
        ? roomMeta.upgrades.map(roomName).join(", ")
        : "";
      const linksList = (roomMeta && Array.isArray(roomMeta.links) && roomMeta.links.length)
        ? roomMeta.links.map(roomName).join(", ")
        : "";

      const allRoomIds = T && T.rooms ? Object.keys(T.rooms).filter(k => k !== "sacrificial") : [];
      const curEditId = (baseCell && baseCell.id) || "";
      const curTier = (baseCell && baseCell.t) || 1;
      const curMask = (baseCell && baseCell.mask) || 15;
      const maxT = curEditId ? roomMaxTier(curEditId) : 1;
      const isRunMode = Boolean(templeState && templeState.run);
      const runInfoForInsp = (isRunMode && T && typeof T.runLayout === "function") ? T.runLayout(templeState) : null;
      const needsNewArch = Boolean(runInfoForInsp && runInfoForInsp.needsArchitect);

      return `<div id="templeTileInspector" class="temple-inspector">
        <div class="temple-inspector-hdr">
          <div style="display:flex;align-items:center;gap:7px;flex-wrap:wrap;">
            <span class="pill pill-amber pill-xs num">${ctx.escHtml(coordLabel)}</span>
            <b style="font-size:12.5px;">${ctx.escHtml(id ? roomName(id) : (i === ATZIRI_IDX ? "Atziri's Door" : "Empty Tile"))}</b>
            ${id && roomMaxTier(id) > 1 && activeCell.t ? `<span class="pill pill-xs num">Tier ${ctx.escHtml(romanTier(activeCell.t))}</span>` : ""}
            ${id === "path" ? `<span class="pill pill-blue pill-xs">${ctx.ico("compass")} ${ctx.escHtml(formatMaskShort(activeCell.mask))}</span>` : ""}
            ${priceStr ? `<span class="pill pill-green pill-xs num">${ctx.escHtml(priceStr)}</span>` : ""}
          </div>
          <button id="templeInspCloseBtn" type="button" class="btn btn-icon btn-ghost" style="width:22px;height:22px;font-size:13px;" aria-label="Close Tile Inspector">×</button>
        </div>

        <div class="temple-inspector-rule ${id ? (benchDestroys ? "is-danger" : "is-safe") : ""}">
          <div style="display:flex;align-items:center;gap:6px;margin-bottom:3px;font-weight:700;font-size:11px;">
            ${id ? (benchDestroys ? `${ctx.ico("stop")} DO NOT CLICK BENCH — DESTROYS ROOM` : `${ctx.ico("check")} INSIDE THIS ROOM`) : `${ctx.ico("info")} TILE INFO`}
          </div>
          ${dangerNote ? `<div><b>Warning:</b> ${ctx.escHtml(dangerNote)}</div>` : ""}
          ${safeNote ? `<div style="${dangerNote ? "margin-top:4px;color:var(--sage-bright);" : ""}">${ctx.escHtml(safeNote)}</div>` : ""}
          ${(!dangerNote && !safeNote) ? `<div>${ctx.escHtml(fallbackRule)}</div>` : ""}
          ${upgradesList ? `<div class="dim" style="font-size:10.5px;margin-top:4px;"><b>Upgrades from:</b> ${ctx.escHtml(upgradesList)}</div>` : ""}
          ${linksList ? `<div class="dim" style="font-size:10.5px;margin-top:2px;"><b>Connects to:</b> ${ctx.escHtml(linksList)}</div>` : ""}
        </div>

        ${isRunMode ? `
          <div class="temple-editor-controls">
            <span class="temple-setting-lbl">After-Run Sync:</span>
            ${needsNewArch && i !== ENTRANCE_IDX ? `<button id="templePlaceNewArchBtn" type="button" class="btn btn-sm btn-amethyst">Place New Architect Here</button>` : ""}
            <button id="templeMarkLostBtn" type="button" class="btn btn-sm btn-red">Mark Lost / Cleared</button>
            <button id="templeRestoreTileBtn" type="button" class="btn btn-sm btn-green">Restore Tile</button>
          </div>
        ` : (i === ENTRANCE_IDX ? `
          <div class="dim" style="font-size:10.5px;">E9 is the fixed Temple Entrance (must keep entrance exit open).</div>
        ` : `
          <div class="temple-editor-controls">
            <select id="templeEditRoomSel" class="temple-select" aria-label="Edit room type">
              <option value="" ${!curEditId ? "selected" : ""}>Empty</option>
              ${allRoomIds.map(rid => `<option value="${ctx.escHtml(rid)}" ${curEditId === rid ? "selected" : ""}>${ctx.escHtml(roomName(rid))}</option>`).join("")}
            </select>
            ${curEditId && maxT > 1 ? `
              <select id="templeEditTierSel" class="temple-select" style="width:74px;" aria-label="Edit room tier">
                ${Array.from({ length: maxT }, (_, n) => `<option value="${n + 1}" ${curTier === n + 1 ? "selected" : ""}>Tier ${romanTier(n + 1)}</option>`).join("")}
              </select>
            ` : ""}
            ${curEditId === "path" ? `
              <select id="templeEditMaskSel" class="temple-select" aria-label="Edit path exits">
                ${(T && Array.isArray(T.paths) ? T.paths : DEFAULT_PATHS).map(m => `<option value="${m}" ${curMask === m ? "selected" : ""}>${ctx.escHtml(formatMaskShort(m))} (${ctx.escHtml(formatMaskLong(m))})</option>`).join("")}
              </select>
            ` : ""}
            ${curEditId ? `
              <label class="temple-check-chip"><input id="templeEditLockedChk" type="checkbox" ${baseCell && baseCell.locked ? "checked" : ""} /><span>Protected</span></label>
              ${maxT > 1 ? `<label class="temple-check-chip"><input id="templeEditQuipChk" type="checkbox" ${baseCell && baseCell.upgraded ? "checked" : ""} /><span>Quipolatl +1</span></label>` : ""}
              ${curEditId === "path" ? `<label class="temple-check-chip"><input id="templeEditConvChk" type="checkbox" ${baseCell && baseCell.converted ? "checked" : ""} /><span>Was a room</span></label>` : ""}
            ` : ""}
            <button id="templeEditApplyBtn" type="button" class="btn btn-sm btn-brass">Apply</button>
            ${curEditId ? `<button id="templeEditClearBtn" type="button" class="btn btn-sm btn-ghost">Clear</button>` : ""}
          </div>
        `)}
      </div>`;
    }

    function renderEncounterPanel() {
      if (!templeState || !templeState.encounter) return "";
      const enc = templeState.encounter;
      const isConsole = enc.kind === "console";
      const restrictedPool = (isConsole && T && typeof T.pool === "function")
        ? T.pool(templeState.board, enc)
        : ((T && Array.isArray(T.restricted)) ? T.restricted : []);
      const encPlan = solveActiveEncounter();
      const verdicts = (isConsole && T && typeof T.buildConsoleVerdicts === "function")
        ? T.buildConsoleVerdicts(templeState, encPlan, economyData)
        : null;

      let bodyHtml = "";
      if (isConsole && verdicts) {
        const parts = [];
        if (verdicts.needsGreenSlots) {
          parts.push(`<div class="temple-item-card is-warn" style="padding:8px 10px;">
            <div style="flex:1;">
              <div class="temple-item-title" style="color:var(--gold-bright);">${ctx.ico("camera")} Mark Glowing Green Slots to Solve</div>
              <div class="temple-item-sub">1) Click <b>Continue</b> on Doryani in-game so the grid is clear. 2) Click any reward card on the left so valid empty tiles glow green. 3) Press <b>Ctrl+V</b> with a screenshot here — or click those green tiles on the 9x9 board to the left.</div>
            </div>
          </div>`);
        }
        if (verdicts.noSafeSlot) {
          parts.push(`<div class="temple-item-card is-danger" style="padding:8px 10px;">
            <div style="flex:1;">
              <div class="temple-item-title" style="color:var(--crimson-bright);">${ctx.ico("warn")} No Safe Slot for Royal Access Chamber</div>
              <div class="temple-item-sub">Every marked glowing slot would expose Royal Access without Atziri's Door (E1). Mark more green slots if available, or skip Royal Access this run.</div>
            </div>
          </div>`);
        }

        const plannedAll = [...verdicts.mustPlace, ...verdicts.includedOptional];
        if (plannedAll.length) {
          parts.push(`<div class="temple-enc-section-hdr"><span>PLACE IN-GAME NOW (${plannedAll.length})</span><span class="dim">Click these in order at Xipocado's Console</span></div>`);
          parts.push(`<div class="temple-steps-list">${plannedAll.map((m, idx) => `<div class="temple-step-card kind-place" data-temple-focus="${m.tileIndex}">
            <span class="temple-step-num">R${idx + 1}</span>
            <div class="temple-step-body">
              <div class="temple-step-title-row">
                <span>Place ${ctx.escHtml(m.roomName)}</span>
                <span style="display:inline-flex;gap:4px;align-items:center;flex-wrap:wrap;">
                  ${m.priceText ? `<span class="pill pill-green pill-xs num">${ctx.escHtml(m.priceText)}</span>` : ""}
                  <span class="pill pill-amber pill-xs num">${ctx.escHtml(m.coord)}</span>
                  ${m.isPick ? `<button type="button" class="btn btn-sm btn-ghost temple-enc-opt-rem" data-enc-opt-idx="${m.index}" style="padding:1px 6px;font-size:10px;">Remove</button>` : ""}
                </span>
              </div>
              <div class="temple-step-why">${ctx.escHtml(m.reason)}</div>
            </div>
          </div>`).join("")}</div>`);
        } else if (!verdicts.needsGreenSlots && (enc.cards || []).length) {
          parts.push(`<div class="temple-item-card" style="padding:7px 9px;border-color:var(--border-gold);">
            <div style="flex:1;">
              <div class="temple-item-title" style="color:var(--gold-bright);">No Mandatory Placements Required</div>
              <div class="temple-item-sub">None of these cards are required for your main route. Pick any optional vaults below if you want to loot them, or click <b>Done Placing</b> to skip them and keep your grid clean.</div>
            </div>
          </div>`);
        }

        if (verdicts.optionalChoices.length) {
          parts.push(`<div class="temple-enc-section-hdr"><span>OPTIONAL VAULTS — SAFE TO ADD (${verdicts.optionalChoices.length})</span><span class="dim">Click + Place to add to your plan &amp; get next slot</span></div>`);
          parts.push(`<div class="temple-steps-list">${verdicts.optionalChoices.map((m) => `<div class="temple-step-card kind-opt" data-temple-focus="${m.tileIndex}">
            <span class="temple-step-num is-opt">OPT</span>
            <div class="temple-step-body">
              <div class="temple-step-title-row">
                <span>${ctx.escHtml(m.roomName)}</span>
                <span style="display:inline-flex;gap:4px;align-items:center;flex-wrap:wrap;">
                  ${m.priceText ? `<span class="pill pill-xs num">${ctx.escHtml(m.priceText)}</span>` : ""}
                  <span class="pill pill-blue pill-xs num">${ctx.escHtml(m.coord)}</span>
                  <button type="button" class="btn btn-sm btn-brass temple-enc-opt-add" data-enc-opt-idx="${m.index}" style="padding:1px 7px;font-size:10px;">+ Place at ${ctx.escHtml(m.coord)}</button>
                </span>
              </div>
              <div class="temple-step-why">${ctx.escHtml(m.reason)}</div>
            </div>
          </div>`).join("")}</div>`);
        }

        if (!verdicts.needsGreenSlots && verdicts.skipCards.length) {
          parts.push(`<div class="temple-enc-section-hdr"><span>SKIP / LEAVE UNPLACED (${verdicts.skipCards.length})</span><span class="dim">You do not have to place all offered cards</span></div>`);
          parts.push(`<div class="temple-steps-list">${verdicts.skipCards.map((m) => `<div class="temple-step-card kind-skip">
            <span class="temple-step-num is-skip">SKIP</span>
            <div class="temple-step-body">
              <div class="temple-step-title-row">
                <span>${ctx.escHtml(m.roomName)}</span>
                ${m.priceText ? `<span class="pill pill-xs num">${ctx.escHtml(m.priceText)}</span>` : ""}
              </div>
              <div class="temple-step-why">${ctx.escHtml(m.reason)}</div>
            </div>
          </div>`).join("")}</div>`);
        }

        if ((enc.cards || []).length && !verdicts.needsGreenSlots) {
          parts.push(`<div class="dim" style="font-size:11px;">${ctx.escHtml(verdicts.allDoneNote)}</div>`);
        }
        bodyHtml = parts.join("");
      } else {
        bodyHtml = (encPlan && Array.isArray(encPlan.moves) && encPlan.moves.length)
          ? `<div class="temple-steps-list">${encPlan.moves.map((m, idx) => `<div class="temple-step-card kind-place" data-temple-focus="${m.i}">
              <span class="temple-step-num">R${idx + 1}</span>
              <div class="temple-step-body">
                <div class="temple-step-title-row">
                  <span>${isConsole ? "Place" : "Sacrifice"} ${ctx.escHtml(roomName(m.card && m.card.id))}</span>
                  <span class="pill pill-amber pill-xs num">${ctx.escHtml(fmtCoord(m.i))}</span>
                </div>
                <div class="temple-step-why">${m.optional ? "Optional high-value reward slot." : "Recommended placement."}</div>
              </div>
            </div>`).join("")}</div>`
          : `<div class="dim" style="font-size:11.5px;">${isConsole
            ? "1) Click offered reward cards below, 2) click the glowing empty tiles on the 9x9 board to mark valid slots — solver will rank exact placements."
            : "Click eligible rooms on the 9x9 board to mark Sacrificial Altar targets."}</div>`;
      }

      const canApplyEnc = Boolean(
        (encPlan && Array.isArray(encPlan.board))
        || (isConsole && verdicts && !verdicts.needsGreenSlots)
      );

      return `<div class="card temple-encounter-card">
        <div class="temple-phase-kicker" style="color:var(--magenta);">
          <span>${ctx.ico("spark")} ${isConsole ? "ARCHITECT DEFEATED — XIPOCADO'S CONSOLE REWARDS" : "SACRIFICIAL ALTAR ENCOUNTER"}</span>
          <button id="templeCancelEncounterBtn" type="button" class="btn btn-sm btn-ghost">Close</button>
        </div>

        ${isConsole ? `
          <div style="display:flex;gap:6px;flex-wrap:wrap;align-items:center;">
            <span class="temple-setting-lbl">Offered Cards (${(enc.cards || []).length}):</span>
            ${(enc.cards || []).map((c, ci) => `<span class="temple-tray-chip">${ctx.escHtml(roomName(c.id))}<button type="button" class="temple-enc-rem-card" data-enc-cidx="${ci}" aria-label="Remove reward card">×</button></span>`).join("")}
          </div>
          <div class="temple-chip-picker">
            ${restrictedPool.map(rid => `<button type="button" class="btn btn-sm temple-enc-add-card" data-enc-rid="${ctx.escHtml(rid)}" style="padding:2px 7px;font-size:10.5px;">+ ${ctx.escHtml(roomName(rid))}</button>`).join("")}
          </div>
          <div class="dim" style="font-size:11px;">Marked glowing slots: <b class="num">${(enc.tiles || []).length}</b>${(enc.tiles || []).length ? ` (${enc.tiles.map(fmtCoord).join(", ")})` : " — click empty tiles on the left 9x9 board that are glowing green in-game."}</div>
        ` : `
          <div class="dim" style="font-size:11px;">Marked altar targets: <b class="num">${(enc.tiles || []).length}</b> — click eligible rooms on the board.</div>
        `}

        ${bodyHtml}

        <div style="display:flex;gap:7px;flex-wrap:wrap;">
          <button id="templeApplyEncounterBtn" type="button" class="btn btn-sm btn-brass" ${canApplyEnc ? "" : "disabled"}>${isConsole ? "Done Placing -> Back to Temple Run" : "Apply Altar Sacrifice"}</button>
          <button id="templeClearEncTilesBtn" type="button" class="btn btn-sm btn-ghost">Clear Marked Slots</button>
        </div>

        ${isConsole ? renderUniqueLookupBox("enc") : ""}
      </div>`;
    }

    function renderUniqueLookupBox(idSuffix) {
      return `<div class="subbox" style="margin-top:4px;">
        <div class="subbox-hdr" style="margin-bottom:5px;">
          <b>${ctx.ico("search")} Ancient Reliquary Unique Price Checker</b>
          <span class="dim" style="font-size:10px;">Live League Economy</span>
        </div>
        <div class="temple-lookup-row">
          <input id="templeUniqueInput_${idSuffix}" class="temple-unique-input" type="text" value="${ctx.escHtml(uniqueQuery)}" placeholder="Type Unique name from Reliquary card (e.g. Astramentis)..." aria-label="Lookup Ancient Reliquary Unique price" />
          <button type="button" class="btn btn-sm btn-brass temple-unique-btn" data-uid-src="templeUniqueInput_${idSuffix}" ${uniqueLoading ? "disabled" : ""}>${uniqueLoading ? "Checking..." : "Check Price"}</button>
        </div>
        ${uniqueError ? `<div class="dim" style="font-size:11px;margin-top:5px;color:var(--crimson-bright);">${ctx.escHtml(uniqueError)}</div>` : ""}
        ${uniqueMatches.length ? `<div class="temple-lookup-results mt-8">
          ${uniqueMatches.slice(0, 6).map(m => {
            const pStr = formatPrice(m.ex, m.div) || "Unpriced";
            return `<div class="temple-lookup-hit">
              <div style="display:flex;align-items:center;gap:7px;min-width:0;flex:1;">
                ${m.iconUrl ? renderSafeImg(m.iconUrl, "temple-medallion-ico", "UNQ") : ""}
                <div style="min-width:0;">
                  <div style="font-weight:700;color:var(--unique);white-space:nowrap;overflow:hidden;text-overflow:ellipsis;">${ctx.escHtml(m.name)}</div>
                  <div class="dim" style="font-size:10px;">${ctx.escHtml(m.baseType || "")}</div>
                </div>
              </div>
              <div style="display:flex;align-items:center;gap:6px;flex-shrink:0;">
                <span class="pill pill-amber pill-xs num">${ctx.escHtml(pStr)}</span>
                ${m.tradeUrl ? `<button type="button" class="btn btn-sm btn-ghost temple-open-url-btn" data-url="${ctx.escHtml(m.tradeUrl)}" style="padding:2px 6px;font-size:10px;">${ctx.ico("trade")} Trade</button>` : ""}
              </div>
            </div>`;
          }).join("")}
        </div>` : ""}
      </div>`;
    }

    function renderRunSyncPanel() {
      if (!templeState || !templeState.run) return "";
      const run = templeState.run;
      const rl = (T && typeof T.runLayout === "function") ? T.runLayout(templeState) : null;
      const lossCnt = rl && Array.isArray(rl.changes) ? rl.changes.length : 0;
      const needsNewArch = Boolean(rl && rl.needsArchitect);
      const canArchNow = Boolean(run.step === "architect" || (T && typeof T.canUseConsole === "function" && T.canUseConsole(templeState)));
      const atziriNow = run.step === "atziri";

      const hasBranchA = canArchNow || atziriNow;
      return `<div class="card temple-phase-card temple-next-step-card">
        <div class="temple-phase-kicker" style="color:var(--gold-bright);">
          <span>${ctx.ico("compass")} WHAT HAPPENS NEXT IN-GAME</span>
          <span class="pill pill-amber pill-xs">Step 2 → 3</span>
        </div>

        ${justFinishedConsole ? `
          <div class="temple-item-card" style="padding:7px 9px;border-color:var(--border-sage);background:rgba(42, 82, 58, 0.22);">
            <div style="flex:1;">
              <div class="temple-item-title" style="color:var(--sage-bright);">${ctx.ico("check")} Boss Reward Rooms Added — Finish Looting</div>
              <div class="temple-item-sub">Exit Xipocado's Console, finish looting, then leave &amp; close the Temple and press <b>Ctrl+V</b> with your next Console screenshot.</div>
            </div>
          </div>
        ` : ""}

        <div class="${hasBranchA ? "temple-branch-grid" : ""}">
          ${hasBranchA ? `
            <div class="temple-branch-box is-boss">
              <div class="temple-branch-head">
                <b>${atziriNow ? "Branch A · Killed Atziri?" : "Branch A · Killed Architect?"}</b>
                <span class="pill pill-violet pill-xs">Mid-Run</span>
              </div>
              <div class="temple-branch-sub">
                ${atziriNow
                  ? "Killing Atziri resets the Temple. Skip to keep farming."
                  : "Open Xipocado's Console, click a card so tiles glow green, then <b>Ctrl+V</b> — or click below:"}
              </div>
              <div class="temple-turn-actions" style="margin-top:6px;">
                ${atziriNow
                  ? `<button id="templeRunKilledAtziriBtn" type="button" class="btn btn-sm btn-amethyst">Defeated Atziri (Reset)</button>`
                  : `<button id="templeRunKilledArchBtn" type="button" class="btn btn-sm btn-amethyst">Architect Defeated (Add Boss Rooms)</button>`}
              </div>
            </div>
          ` : ""}

          <div class="temple-branch-box is-close">
            <div class="temple-branch-head">
              <b>${hasBranchA ? "Branch B · Leave & Close Temple" : "Next Step · Leave & Close Temple"}</b>
              <span class="pill pill-green pill-xs">1-Paste Auto-Sync</span>
            </div>
            <div class="temple-branch-sub">
              Leave &amp; click <b>Close Temple</b> in-game so rooms collapse/delete and next hand deals, then screenshot Console &amp; press <b>Ctrl+V</b>.
            </div>
            <div class="temple-turn-actions" style="margin-top:6px;">
              <button id="templePostClosePasteBtn" type="button" class="btn btn-sm btn-brass">${ctx.ico("camera")} Paste Post-Close Console (Ctrl+V)</button>
            </div>
          </div>
        </div>

        <details class="clean-details temple-manual-sync-details">
          <summary style="font-size:11px;">
            <span>No screenshot? Sync collapsed rooms manually (<span class="num">${lossCnt}</span> predicted)</span>
            <span class="summary-hint">Manual</span>
          </summary>
          <div style="display:flex;flex-direction:column;gap:7px;margin-top:8px;">
            ${needsNewArch ? `<div class="dim" style="font-size:11px;color:var(--gold-bright);">Click where the Architect respawned on the Diamond and press <b>Place New Architect Here</b>.</div>` : ""}
            <div class="dim" style="font-size:11px;">Click any tile on the board to mark it Lost or Restored, then finish sync:</div>
            <div class="temple-turn-actions">
              <button id="templeRunFinishBtn" type="button" class="btn btn-sm btn-ghost">Finish Sync Manually (Next Turn)</button>
            </div>
          </div>
        </details>
      </div>`;
    }

    function renderCoachColumn() {
      const g = currentGuide || {};
      const inside = (g.insideTemple && typeof g.insideTemple === "object") ? g.insideTemple : {};
      const steps = Array.isArray(g.consoleSteps) ? g.consoleSteps : [];
      const stats = g.summaryStats;
      const st = templeState || {};

      // Summary stat pills
      let statsPills = "";
      let guideNoteHtml = "";
      if (Array.isArray(stats)) {
        statsPills = stats.map(s => `<span class="pill pill-xs num">${ctx.escHtml(s.label)}: ${ctx.escHtml(s.value)}</span>`).join("");
      } else if (stats && typeof stats === "object") {
        const items = [];
        if (stats.strategyLabel) items.push(stats.strategyLabel);
        if (stats.currentRooms != null) {
          items.push(stats.targetRooms ? `Rooms: ${stats.currentRooms}/${stats.targetRooms}` : `Rooms: ${stats.currentRooms}`);
        } else if (stats.rooms != null) {
          items.push(`Rooms: ${stats.rooms}`);
        }
        if (stats.runsEstimate != null && Number.isFinite(Number(stats.runsEstimate)) && stats.runsEstimate > 0) {
          items.push(`~${Math.round(stats.runsEstimate)} runs to target`);
        }
        if (stats.tier3Plus != null || stats.t3Plus != null) items.push(`T3/T4: ${stats.tier3Plus ?? stats.t3Plus}`);
        if (stats.protectedCount != null || stats.locked != null) items.push(`Protected: ${stats.protectedCount ?? stats.locked}`);
        if (Array.isArray(stats.keyBonuses) && stats.keyBonuses.length) {
          const topB = stats.keyBonuses.slice(0, 2).map(b => `${b.label} +${b.after}%`);
          topB.forEach(t => items.push(t));
        }
        statsPills = items.map(t => `<span class="pill pill-xs num">${ctx.escHtml(t)}</span>`).join("");
        if (stats.guideNote && (stats.guideNote.label || stats.guideNote.detail)) {
          guideNoteHtml = `<div class="dim" style="font-size:11px;margin-top:6px;padding-top:6px;border-top:1px solid var(--border);">
            ${stats.guideNote.label ? `<b style="color:var(--gold-bright);">${ctx.escHtml(stats.guideNote.label)}:</b> ` : ""}${ctx.escHtml(stats.guideNote.detail || "")}
          </div>`;
        }
      }

      const placedCount = Array.isArray(st.board)
        ? st.board.filter((c, idx) => idx !== 76 && idx !== 4 && c && c.id && c.id !== "architect").length
        : 0;
      const isFreshEmptyBoard = Boolean(!st.run && !st.encounter && (!Array.isArray(st.hand) || st.hand.length === 0) && placedCount === 0);

      // Phase 1: Console Steps
      const stepsHtml = (!isFreshEmptyBoard && steps.length)
        ? steps.map((s, idx) => {
            const num = s.num != null ? s.num : (s.step != null ? s.step : (idx + 1));
            const ti = Number.isInteger(s.tileIndex)
              ? s.tileIndex
              : (Number.isInteger(s.i) ? s.i : (Number.isInteger(s.tile) ? s.tile : parseCoordStr(s.coord || s.at)));
            const coordStr = s.coord || s.at || (ti >= 0 ? fmtCoord(ti) : "");
            const rawKind = String(s.kind || s.type || "place").toLowerCase();
            const kind = rawKind === "uromoti" ? "place" : (rawKind === "medallion-room" ? "upgrade" : (rawKind === "discard" ? "warn" : rawKind));
            const title = s.title || s.action || s.label || s.text || "Action";
            const why = s.detail || s.why || s.reason || s.sub || s.note || "";
            const compass = s.exits || s.compass || (Number.isInteger(s.mask) && s.mask > 0 && s.mask < 15 ? formatMaskShort(s.mask) : "");
            const medLabel = s.plainMedallion || (s.medallionId ? plainMedallionLabel(s.medallionId) : (s.medallion ? plainMedallionLabel(s.medallion) : ""));

            let inlineActionHtml = "";
            if (rawKind === "medallion-room" && s.medallionId === "extra" && ti >= 0) {
              inlineActionHtml = `<div class="temple-step-inline-act">
                <button type="button" class="btn btn-sm btn-brass temple-room-med-extra" data-rm-tile="${ti}" style="padding:2px 8px;font-size:10.5px;">Mark +1 Reward Applied (Estazunti)</button>
              </div>`;
            } else if (rawKind === "medallion-room" && s.medallionId === "reward" && ti >= 0) {
              const rerollOpts = (T && Array.isArray(T.restricted) ? T.restricted : []).filter(rid => rid !== "access");
              inlineActionHtml = `<div class="temple-step-inline-act">
                <select class="temple-select temple-hayoxi-sel" data-rm-tile="${ti}" style="max-width:155px;padding:2px 6px;font-size:10.5px;" aria-label="Reroll reward room result">
                  ${rerollOpts.map(rid => `<option value="${ctx.escHtml(rid)}">${ctx.escHtml(roomName(rid))}</option>`).join("")}
                </select>
                <button type="button" class="btn btn-sm btn-amethyst temple-room-med-hayoxi" data-rm-tile="${ti}" style="padding:2px 8px;font-size:10.5px;">Apply Reroll (Hayoxi)</button>
              </div>`;
            }

            return `<div class="temple-step-card kind-${ctx.escHtml(kind)}" ${ti >= 0 ? `data-temple-focus="${ti}"` : ""}>
              <span class="temple-step-num">${ctx.escHtml(num)}</span>
              <div class="temple-step-body">
                <div class="temple-step-title-row">
                  <span>${ctx.escHtml(title)}</span>
                  ${coordStr ? `<span class="pill pill-amber pill-xs num">${ctx.escHtml(coordStr)}</span>` : ""}
                  ${compass ? `<span class="pill pill-blue pill-xs">${ctx.ico("compass")} ${ctx.escHtml(compass)}</span>` : ""}
                  ${medLabel && !title.includes(medLabel) ? `<span class="pill pill-violet pill-xs">${ctx.escHtml(medLabel)}</span>` : ""}
                </div>
                ${why ? `<div class="temple-step-why">${ctx.escHtml(why)}</div>` : ""}
                ${inlineActionHtml}
              </div>
            </div>`;
          }).join("")
        : `<div class="temple-onboard-box">
            <div class="temple-onboard-title">Exact 3-Step In-Game Loop</div>
            <ol class="temple-onboard-steps">
              <li><b>At the Console:</b> Screenshot your Temple Console (<code>Win+Shift+S</code>) and press <b>Ctrl+V</b> here. Place the glowing numbered rooms (<code>1, 2, 3</code>) on matching Diamond tiles.</li>
              <li><b>Inside the Temple:</b> Click <b>I Placed These → Enter Temple</b> to switch to your clean Loot / Boss / Do-Not-Click sheet. Killed the Architect? Paste Xipocado's Console screenshot (<b>Ctrl+V</b>).</li>
              <li><b>Leave &amp; Close Temple:</b> Once rooms collapse/delete and your next hand deals, screenshot the new Console and press <b>Ctrl+V</b> — Omen auto-syncs losses and solves the next turn!</li>
            </ol>
          </div>`;

      // Phase 2: Boss Verdict
      const bv = inside.bossVerdict;
      let bossHtml = "";
      if (bv) {
        const bvObj = typeof bv === "string" ? { title: bv, reason: "", tone: "warn" } : bv;
        const rawTone = String(bvObj.tone || bvObj.severity || bvObj.verdict || bvObj.action || "").toLowerCase();
        const toneCls = (rawTone === "fight" || rawTone.includes("red") || rawTone.includes("crimson") || rawTone.includes("kill"))
          ? "tone-red"
          : ((rawTone === "safe" || rawTone.includes("green") || rawTone.includes("skip")) ? "tone-green" : "tone-amber");
        const bvTitle = bvObj.title || bvObj.headline || bvObj.label || bvObj.verdict || "Boss Guidance";
        const bvReason = bvObj.reason || bvObj.detail || bvObj.why || "";
        const bvCoord = bvObj.bossCoord || bvObj.coord || (Number.isInteger(bvObj.i) ? fmtCoord(bvObj.i) : "");
        const bvFocus = Number.isInteger(bvObj.i) ? bvObj.i : parseCoordStr(bvCoord);
        bossHtml = `<div class="temple-boss-banner ${toneCls}" ${bvFocus >= 0 ? `data-temple-focus="${bvFocus}"` : ""}>
          <span style="margin-top:2px;flex-shrink:0;">${ctx.ico("skull")}</span>
          <div style="flex:1;">
            <div style="display:flex;align-items:center;gap:6px;flex-wrap:wrap;">
              <span class="temple-boss-title">${ctx.escHtml(bvTitle)}</span>
              ${bvCoord ? `<span class="pill pill-xs num">${ctx.escHtml(bvCoord)}</span>` : ""}
            </div>
            ${bvReason ? `<div class="temple-item-sub">${ctx.escHtml(bvReason)}</div>` : ""}
          </div>
        </div>`;
      }

      // Spymaster Risk (bridge.mjs returns an array; guard empty array!)
      const rawSpyRisk = inside.spymasterRisk;
      const spyList = Array.isArray(rawSpyRisk) ? rawSpyRisk : (rawSpyRisk ? [rawSpyRisk] : []);
      const spyHtml = spyList.length
        ? spyList.map((sr) => {
            const srObj = typeof sr === "string" ? { title: "Spymaster Risk", warning: sr } : sr;
            const ti = Number.isInteger(srObj.tileIndex) ? srObj.tileIndex : parseCoordStr(srObj.coord);
            return `<div class="temple-item-card is-danger" ${ti >= 0 ? `data-temple-focus="${ti}"` : ""}>
              <div>
                <div class="temple-item-title" style="color:var(--crimson-bright);">${ctx.ico("warn")} ${ctx.escHtml(srObj.title || (srObj.coord ? `Spymaster Exposed at ${srObj.coord}` : "Spymaster Destabilization Risk"))}</div>
                <div class="temple-item-sub">${ctx.escHtml(srObj.warning || srObj.detail || srObj.reason || srObj.message || "")}</div>
              </div>
            </div>`;
          }).join("")
        : "";

      // Must Loot
      const mustLoot = Array.isArray(inside.mustLoot) ? inside.mustLoot : [];
      const lootHtml = mustLoot.length
        ? mustLoot.map(item => {
            const rid = item.roomId || item.id || "";
            const ti = Number.isInteger(item.tileIndex)
              ? item.tileIndex
              : (Number.isInteger(item.i) ? item.i : (Number.isInteger(item.tile) ? item.tile : parseCoordStr(item.coord || item.at)));
            const coordStr = item.coord || item.at || (ti >= 0 ? fmtCoord(ti) : "");
            const econ = getRoomEconomy(rid);
            const pTxt = item.priceText || item.valueText
              || formatPrice(item.priceEx ?? item.estEx ?? item.ex ?? (econ && econ.estEx), item.priceDiv ?? item.estDiv ?? item.div ?? (econ && econ.estDiv));
            const titleText = item.roomName || item.title || item.name || item.room || roomName(rid);
            const subText = item.action || item.reason || item.detail || item.note || "";
            return `<div class="temple-item-card is-loot" ${ti >= 0 ? `data-temple-focus="${ti}"` : ""}>
              <div style="flex:1;">
                <div class="temple-item-title">
                  ${ctx.ico("check")}
                  <span>${ctx.escHtml(titleText)}</span>
                  ${coordStr ? `<span class="pill pill-xs num">${ctx.escHtml(coordStr)}</span>` : ""}
                  ${item.itemName ? `<span class="pill pill-amber pill-xs">${ctx.escHtml(item.itemName)}</span>` : ""}
                </div>
                ${subText ? `<div class="temple-item-sub">${ctx.escHtml(subText)}</div>` : ""}
              </div>
              ${pTxt ? `<span class="pill pill-green pill-xs num" style="flex-shrink:0;">${ctx.escHtml(pTxt)}</span>` : ""}
            </div>`;
          }).join("")
        : `<div class="dim" style="font-size:11.5px;">No special must-loot vaults or T3+ Infuser rooms reachable yet.</div>`;

      // Do Not Touch
      const doNotTouch = Array.isArray(inside.doNotTouch) ? inside.doNotTouch : [];
      const dntHtml = doNotTouch.length
        ? doNotTouch.map(item => {
            const rid = item.roomId || item.id || "";
            const ti = Number.isInteger(item.tileIndex)
              ? item.tileIndex
              : (Number.isInteger(item.i) ? item.i : (Number.isInteger(item.tile) ? item.tile : parseCoordStr(item.coord || item.at)));
            const coordStr = item.coord || item.at || (ti >= 0 ? fmtCoord(ti) : "");
            const econ = getRoomEconomy(rid);
            const cashShort = formatPrice(item.cashoutEx ?? item.estEx ?? item.ex ?? (econ && econ.estEx), item.cashoutDiv ?? item.estDiv ?? item.div ?? (econ && econ.estDiv));
            const titleText = item.roomName || item.title || item.name || item.room || roomName(rid);
            const subText = item.warning || item.reason || item.detail || item.note || "Clicking this bench destroys the room!";
            return `<div class="temple-item-card is-danger" ${ti >= 0 ? `data-temple-focus="${ti}"` : ""}>
              <div style="flex:1;">
                <div class="temple-item-title" style="color:var(--crimson-bright);">
                  ${ctx.ico("stop")}
                  <span>${ctx.escHtml(titleText)}${item.deviceName ? ` · ${ctx.escHtml(item.deviceName)}` : ""}</span>
                  ${coordStr ? `<span class="pill pill-red pill-xs num">${ctx.escHtml(coordStr)}</span>` : ""}
                </div>
                <div class="temple-item-sub">${ctx.escHtml(subText)}</div>
                ${item.cashoutText ? `<div class="dim" style="font-size:10.5px;margin-top:2px;">${ctx.escHtml(item.cashoutText)}</div>` : ""}
              </div>
              ${cashShort ? `<span class="pill pill-amber pill-xs num" style="flex-shrink:0;" title="Estimated orb value if you intentionally cash out this room">Cash-out ${ctx.escHtml(cashShort)}</span>` : ""}
            </div>`;
          }).join("")
        : `<div class="dim" style="font-size:11.5px;">No fragile destabilizing benches currently at risk.</div>`;

      // Medallions to Pick Up / Discard
      const pickMeds = Array.isArray(inside.pickUpMedallions) ? inside.pickUpMedallions.slice(0, 3) : [];
      const discMed = inside.discardMedallion || null;
      const medsHtml = [
        ...pickMeds.map((m, idx) => {
          const mk = m.item || m.key || m.id || "";
          const label = m.plainLabel || m.plainName || m.plain || m.label || m.title || plainMedallionLabel(mk);
          const vaal = m.vaaliName || m.vaalName || m.vaal || "";
          const imgUrl = m.iconUrl || resolveMedallionImgUrl(mk);
          return `<div class="temple-item-card is-medallion">
            <div style="display:flex;align-items:flex-start;gap:8px;flex:1;">
              ${imgUrl ? renderSafeImg(imgUrl, "temple-medallion-ico", "MED") : ""}
              <div style="flex:1;">
                <div class="temple-item-title">
                  <span class="pill pill-blue pill-xs num">#${idx + 1}</span>
                  <span>${ctx.escHtml(label)}</span>
                  ${vaal && !label.includes(vaal) ? `<span class="dim" style="font-size:10.5px;">(${ctx.escHtml(vaal)})</span>` : ""}
                </div>
                ${(m.reason || m.detail || m.why) ? `<div class="temple-item-sub">${ctx.escHtml(m.reason || m.detail || m.why)}</div>` : ""}
              </div>
            </div>
          </div>`;
        }),
        ...(discMed ? (() => {
          const mk = discMed.item || discMed.key || discMed.id || "";
          const label = discMed.plainLabel || discMed.plainName || discMed.plain || discMed.label || discMed.title || plainMedallionLabel(mk);
          return [`<div class="temple-item-card is-discard">
            <div style="flex:1;">
              <div class="temple-item-title" style="color:var(--crimson-bright);">
                <span class="pill pill-red pill-xs">Safe to Discard (Bag Full)</span>
                <span>${ctx.escHtml(label)}</span>
              </div>
              <div class="temple-item-sub">${ctx.escHtml(discMed.reason || discMed.detail || discMed.why || "Lowest priority medallion if your 6/6 bag is full.")}</div>
            </div>
          </div>`];
        })() : [])
      ].join("");

      const canDone = Boolean(currentPlan && !st.run && !st.encounter && !currentPlan.reroll);
      const hasReroll = Boolean(currentPlan && currentPlan.reroll && !st.run && !st.encounter);
      const canOpenArch = Boolean(T && typeof T.canUseConsole === "function" && T.canUseConsole(st) && st.board && st.board.some(c => c && c.id === "architect"));
      const canOpenAltar = Boolean(T && typeof T.chamber === "function" && !st.encounter && st.board && T.chamber(st.board) >= 0);
      const canExposed = Boolean(T && typeof T.recordExposedRun === "function" && !st.run && !st.encounter && st.board && st.board.some(c => c && c.id === "access") && !canDone);
      const showPhase1Card = !st.run && !st.encounter;
      const inRunMode = Boolean(st.run && !st.encounter);

      const insideTempleBodyHtml = `
        ${bossHtml}
        ${spyHtml}

        ${mustLoot.length ? `
          <div>
            <div class="temple-setting-lbl" style="margin-bottom:4px;color:var(--sage-bright);">Must Loot / Click Inside</div>
            <div class="temple-check-list">${lootHtml}</div>
          </div>
        ` : ""}

        ${doNotTouch.length ? `
          <div>
            <div class="temple-setting-lbl" style="margin-bottom:4px;color:var(--crimson-bright);">Do Not Click (Destroys Room!)</div>
            <div class="temple-check-list">${dntHtml}</div>
          </div>
        ` : ""}

        ${(!mustLoot.length && !doNotTouch.length) ? `
          <div class="dim" style="font-size:11.5px;">${ctx.ico("check")} No fragile benches at risk or special T3+ Infuser rooms reachable yet.</div>
        ` : ""}

        ${medsHtml ? `
          <div>
            <div class="temple-setting-lbl" style="margin-bottom:4px;color:var(--cyan-bright);">Medallions to Grab / Drop</div>
            <div class="temple-check-list is-compact">${medsHtml}</div>
          </div>
        ` : ""}
      `;

      return `
        <div class="card temple-coach-hero">
          <div class="temple-coach-headline">${ctx.escHtml(inRunMode ? "Inside the Temple — Follow Loot & Boss Rules" : (isFreshEmptyBoard ? "Paste Your Vaal Temple Console Screenshot (Ctrl+V)" : (g.headline || "Paste Your Temple Console Screenshot (Ctrl+V)")))}</div>
          <div class="temple-coach-subline">${ctx.escHtml(inRunMode ? "When finished, leave & Close Temple in-game, then press Ctrl+V with the new Console screenshot." : (g.subline || "Hover any step to highlight its exact tile on the PoE 2 Diamond."))}</div>
          ${statsPills ? `<div class="temple-stats-strip">${statsPills}</div>` : ""}
          ${(!inRunMode && guideNoteHtml) ? guideNoteHtml : ""}
        </div>

        ${renderEncounterPanel()}

        ${showPhase1Card ? `
          <div class="card temple-phase-card">
            <div class="temple-phase-kicker">
              <span>${ctx.ico("compass")} ${isFreshEmptyBoard ? "HOW THE 3-STEP LOOP WORKS" : "STEP 1 · AT THE CONSOLE (PLACE IN ORDER)"}</span>
              ${isFreshEmptyBoard ? `<span class="pill pill-green pill-xs">Ready for Ctrl+V</span>` : `<span class="pill pill-amber pill-xs num">${steps.length} step${steps.length === 1 ? "" : "s"}</span>`}
            </div>
            <div class="temple-steps-list">${stepsHtml}</div>

            <div class="temple-turn-actions">
              ${isFreshEmptyBoard ? `
                <button id="templeOnboardPasteBtn" type="button" class="btn btn-sm btn-brass">${ctx.ico("camera")} Paste Console Screenshot (Ctrl+V)</button>
                <button id="templeOnboardDemoBtn" type="button" class="btn btn-sm btn-ghost">Load Sample Temple</button>
              ` : (hasReroll ? `
                <button id="templeRerollDoneBtn" type="button" class="btn btn-sm btn-amethyst">Reroll Hand (Puhuarte)</button>
                <button id="templeSkipRerollBtn" type="button" class="btn btn-sm">Skip Reroll</button>
              ` : `
                <button id="templeDoneInGameBtn" type="button" class="btn btn-sm btn-brass" ${canDone ? "" : "disabled"}>I Placed These → Enter Temple</button>
              `)}
              ${!isFreshEmptyBoard && canOpenArch ? `<button id="templeArchDefeatedBtn" type="button" class="btn btn-sm btn-amethyst">Architect Defeated (Add Boss Rooms)</button>` : ""}
              ${!isFreshEmptyBoard && canOpenAltar ? `<button id="templeAltarOpenBtn" type="button" class="btn btn-sm">Sacrificial Altar</button>` : ""}
              ${!isFreshEmptyBoard && canExposed ? `<button id="templeExposedRunBtn" type="button" class="btn btn-sm btn-ghost">Record Exposed Run</button>` : ""}
            </div>
          </div>

          ${!isFreshEmptyBoard ? `
            <details class="clean-details temple-run-peek">
              <summary style="font-size:11.5px;">
                <span style="display:inline-flex;align-items:center;gap:6px;flex-wrap:wrap;">
                  <span><b>Step 2 Preview:</b> Inside the Temple</span>
                  <span class="pill pill-green pill-xs num">${mustLoot.length} loot</span>
                  ${doNotTouch.length ? `<span class="pill pill-red pill-xs num">${doNotTouch.length} do-not-click</span>` : ""}
                </span>
                <span class="summary-hint">Peek</span>
              </summary>
              <div style="display:flex;flex-direction:column;gap:8px;margin-top:8px;">
                ${insideTempleBodyHtml}
              </div>
            </details>
          ` : ""}
        ` : ""}

        ${inRunMode ? `
          <div class="card temple-phase-card">
            <div class="temple-phase-kicker">
              <span>${ctx.ico("shieldCheck")} STEP 2 · INSIDE THE TEMPLE (LIVE RUN SHEET)</span>
            </div>
            ${insideTempleBodyHtml}
          </div>
          ${renderRunSyncPanel()}
        ` : ""}
      `;
    }

    function renderManualAndEconomyDrawers() {
      const st = templeState || {};
      const hand = Array.isArray(st.hand) ? st.hand : [];
      const inv = Array.isArray(st.inventory) ? st.inventory : [];
      const offeredRooms = (T && Array.isArray(T.offered)) ? T.offered.filter(id => id !== "path") : [];
      const pathMasks = (T && Array.isArray(T.paths)) ? T.paths : DEFAULT_PATHS;
      const medRoomIds = (T && Array.isArray(T.medallionRooms)) ? T.medallionRooms : offeredRooms;
      const ws = st.waystones || { active: 0, target: 0, remaining: 10 };

      // Economy data collections
      const econItemsObj = (economyData && economyData.items) ? economyData.items : {};
      const econItemsArr = Array.isArray(econItemsObj) ? econItemsObj : Object.values(econItemsObj);
      const topCores = (economyData && Array.isArray(economyData.topSoulCores)) ? economyData.topSoulCores : [];
      const topGems = (economyData && Array.isArray(economyData.topLineageGems)) ? economyData.topLineageGems : [];
      const topTheses = (economyData && Array.isArray(economyData.topTheses)) ? economyData.topTheses : [];

      return `
        <details id="templeManualDrawer" class="clean-details">
          <summary>
            <span style="display:inline-flex;align-items:center;gap:8px;flex-wrap:wrap;">
              <span>Manual Hand Cards (${hand.length}/12), Medallion Bag (${inv.length}/6) &amp; Reliquary Lookup</span>
            </span>
            <span class="summary-hint">Expand</span>
          </summary>

          <div style="display:flex;flex-direction:column;gap:10px;margin-top:10px;">
            <div>
              <div style="display:flex;justify-content:space-between;align-items:center;margin-bottom:5px;">
                <span class="temple-setting-lbl">Current Console Hand (${hand.length}/12)</span>
                ${hand.length ? `<button id="templeClearHandBtn" type="button" class="btn btn-sm btn-ghost" style="padding:1px 7px;font-size:10.5px;">Clear Hand</button>` : ""}
              </div>
              <div class="temple-tray-list mb-12">
                ${hand.length
                  ? hand.map((c, idx) => `<span class="temple-tray-chip">${ctx.escHtml(roomName(c.id))}${c.id === "path" ? ` (${ctx.escHtml(formatMaskShort(c.mask))})` : ""}<button type="button" class="temple-rem-hand" data-hand-idx="${idx}" aria-label="Remove hand card">×</button></span>`).join("")
                  : `<span class="dim" style="font-size:11px;">No hand cards queued — click rooms or paths below to add.</span>`}
              </div>
              <div class="temple-chip-picker" style="margin-bottom:6px;">
                ${offeredRooms.map(id => `<button type="button" class="btn btn-sm temple-add-hand" data-add-room="${ctx.escHtml(id)}" style="padding:2px 7px;font-size:10.5px;">+ ${ctx.escHtml(roomName(id))}</button>`).join("")}
              </div>
              <div class="temple-chip-picker">
                ${pathMasks.map(m => `<button type="button" class="btn btn-sm btn-ghost temple-add-path" data-add-mask="${m}" style="padding:2px 7px;font-size:10.5px;border-color:var(--border);">+ Path (${ctx.escHtml(formatMaskShort(m))})</button>`).join("")}
              </div>
            </div>

            <div style="padding-top:8px;border-top:1px solid var(--border);">
              <div style="display:flex;justify-content:space-between;align-items:center;margin-bottom:5px;">
                <span class="temple-setting-lbl">Medallion Bag (${inv.length}/6)</span>
                ${inv.length ? `<button id="templeClearInvBtn" type="button" class="btn btn-sm btn-ghost" style="padding:1px 7px;font-size:10.5px;">Clear Bag</button>` : ""}
              </div>
              <div class="temple-tray-list mb-12">
                ${inv.length
                  ? inv.map((mk, idx) => `<span class="temple-tray-chip">${ctx.escHtml(plainMedallionLabel(mk))}<button type="button" class="temple-rem-inv" data-inv-idx="${idx}" aria-label="Remove medallion">×</button></span>`).join("")
                  : `<span class="dim" style="font-size:11px;">Bag empty — click a medallion below to add.</span>`}
              </div>
              <div class="temple-chip-picker" style="margin-bottom:6px;">
                ${["lock", "upgrade", "reroll", "extra", "reward", "waystone"].map(mk => `<button type="button" class="btn btn-sm temple-add-med" data-add-med="${mk}" style="padding:2px 7px;font-size:10.5px;">+ ${ctx.escHtml(plainMedallionLabel(mk))}</button>`).join("")}
              </div>
              <div style="display:flex;align-items:center;gap:6px;flex-wrap:wrap;">
                <span class="dim" style="font-size:11px;">Add Room Medallion (Uromoti):</span>
                <select id="templeUromotiSel" class="temple-select" aria-label="Uromoti Room">
                  ${medRoomIds.map(id => `<option value="${ctx.escHtml(id)}" ${uromotiRoomPick === id ? "selected" : ""}>${ctx.escHtml(roomName(id))}</option>`).join("")}
                </select>
                <button id="templeAddUromotiBtn" type="button" class="btn btn-sm">+ Add Uromoti</button>
              </div>
            </div>

            <div style="display:flex;align-items:center;gap:12px;flex-wrap:wrap;padding-top:8px;border-top:1px solid var(--border);font-size:11.5px;">
              <span class="temple-setting-lbl">Waystone Mods (Zantipi):</span>
              <label style="display:inline-flex;align-items:center;gap:5px;">Active:
                <input id="templeWsActiveInput" type="number" min="0" max="8" value="${Number(ws.active || 0)}" style="width:54px;padding:3px 6px;" />
              </label>
              <label style="display:inline-flex;align-items:center;gap:5px;">Target Max:
                <input id="templeWsTargetInput" type="number" min="0" max="8" value="${Number(ws.target || 0)}" style="width:54px;padding:3px 6px;" />
              </label>
            </div>

            ${!(st.encounter && st.encounter.kind === "console") ? renderUniqueLookupBox("manual") : ""}
          </div>
        </details>

        <details class="clean-details">
          <summary>
            <span style="display:inline-flex;align-items:center;gap:8px;flex-wrap:wrap;">
              <span>Live PoE 2 1.0.1 Temple Economy Ticker</span>
              <span class="pill pill-amber pill-xs num">${economyData && economyData.loaded ? "Live Rates" : (economyLoading ? "Loading..." : "Offline Fallback")}</span>
            </span>
            <span class="summary-hint">Expand</span>
          </summary>

          <div style="display:flex;flex-direction:column;gap:10px;margin-top:10px;">
            <div style="display:flex;justify-content:space-between;align-items:center;gap:8px;flex-wrap:wrap;">
              <span class="dim" style="font-size:11px;">Live Temple currency, Infuser, Soul Core, Lineage Gem &amp; Ancient Thesis values feeding Omen's solver weights.</span>
              <button id="templeRefreshEconBtn" type="button" class="btn btn-sm btn-ghost" ${economyLoading ? "disabled" : ""}>${ctx.ico("refresh")} Refresh Rates</button>
            </div>

            ${econItemsArr.length ? `
              <div>
                <div class="temple-setting-lbl" style="margin-bottom:5px;">Temple Orbs &amp; Infusers</div>
                <div class="temple-econ-grid">
                  ${econItemsArr.map(it => `<div class="temple-econ-tile">
                    <span style="overflow:hidden;text-overflow:ellipsis;white-space:nowrap;" title="${ctx.escHtml(it.name)}">${ctx.escHtml(it.name)}</span>
                    <span class="num" style="color:var(--gold-bright);font-weight:700;flex-shrink:0;">${ctx.escHtml(formatPrice(it.ex, it.div) || "—")}</span>
                  </div>`).join("")}
                </div>
              </div>
            ` : ""}

            ${topTheses.length ? `
              <div>
                <div class="temple-setting-lbl" style="margin-bottom:5px;">Ancient Theses (1.0.1 Socketables)</div>
                <div class="temple-econ-grid">
                  ${topTheses.map(th => `<div class="temple-econ-tile" title="${ctx.escHtml((th.slotEffects || []).join(" · "))}">
                    <span style="overflow:hidden;text-overflow:ellipsis;white-space:nowrap;">${ctx.escHtml(th.name)}</span>
                    <span class="num" style="color:var(--gold-bright);font-weight:700;flex-shrink:0;">${ctx.escHtml(formatPrice(th.ex, th.div) || "—")}</span>
                  </div>`).join("")}
                </div>
              </div>
            ` : ""}

            ${topCores.length ? `
              <div>
                <div class="temple-setting-lbl" style="margin-bottom:5px;">Top Soul Cores</div>
                <div class="temple-econ-grid">
                  ${topCores.slice(0, 8).map(sc => `<div class="temple-econ-tile">
                    <span style="overflow:hidden;text-overflow:ellipsis;white-space:nowrap;">${ctx.escHtml(sc.name)}</span>
                    <span class="num" style="color:var(--gold-bright);font-weight:700;flex-shrink:0;">${ctx.escHtml(formatPrice(sc.ex, sc.div) || "—")}</span>
                  </div>`).join("")}
                </div>
              </div>
            ` : ""}

            ${topGems.length ? `
              <div>
                <div class="temple-setting-lbl" style="margin-bottom:5px;">Top Lineage Support Gems</div>
                <div class="temple-econ-grid">
                  ${topGems.slice(0, 8).map(lg => `<div class="temple-econ-tile">
                    <span style="overflow:hidden;text-overflow:ellipsis;white-space:nowrap;">${ctx.escHtml(lg.name)}</span>
                    <span class="num" style="color:var(--gold-bright);font-weight:700;flex-shrink:0;">${ctx.escHtml(formatPrice(lg.ex, lg.div) || "—")}</span>
                  </div>`).join("")}
                </div>
              </div>
            ` : ""}
          </div>
        </details>

        <div class="temple-attribution">
          Solver &amp; screenshot engine adapted from HonorCodes/a-temple-solver (MPL-2.0) · Enhanced with PoE 2 1.0.1 data &amp; live economy.
        </div>
      `;
    }

    // -----------------------------------------------------------------------
    // Render & Event Binding
    // -----------------------------------------------------------------------
    function syncHighlightDom() {
      const root = document.getElementById("templeSolverRoot");
      if (!root) return;
      root.querySelectorAll("[data-temple-cell]").forEach((el) => {
        const idx = Number(el.dataset.templeCell);
        el.classList.toggle("is-highlighted", highlightedTileIdx != null && idx === highlightedTileIdx);
      });
      root.querySelectorAll("[data-temple-focus]").forEach((el) => {
        const idx = Number(el.dataset.templeFocus);
        el.classList.toggle("is-active", highlightedTileIdx != null && idx === highlightedTileIdx);
      });
    }

    function render() {
      const root = document.getElementById("templeSolverRoot");
      if (!root) return;

      if (bridgeError) {
        root.innerHTML = `<div class="omen-inline-err">
          <span>${ctx.ico("warn")} ${ctx.escHtml(bridgeError)}</span>
          <button id="templeRetryBridgeBtn" type="button" class="btn btn-sm">Retry</button>
        </div>`;
        const rb = document.getElementById("templeRetryBridgeBtn");
        if (rb) rb.onclick = () => { bridgeError = ""; onTabActivated(); };
        return;
      }

      if (!T || !templeState) {
        root.innerHTML = `<div class="card">${ctx.renderSkeletonRows(5, "omen-skeleton-row")}</div>`;
        return;
      }

      root.innerHTML = `<div class="temple-root">
        ${renderClientBanner()}
        ${renderGoalAndSettingsHeader()}
        ${renderDropzone()}
        ${renderReviewPanel()}
        <div class="temple-workspace">
          <div class="temple-col">${renderBoardColumn()}</div>
          <div class="temple-col">${renderCoachColumn()}</div>
        </div>
        ${renderManualAndEconomyDrawers()}
      </div>`;

      bindEvents(root);
    }

    function bindEvents(root) {
      // Client.txt banner quick clipboard button
      const banPaste = document.getElementById("templeBannerPasteBtn");
      if (banPaste) banPaste.onclick = () => readClipboardImageManual();
      const postClosePaste = document.getElementById("templePostClosePasteBtn");
      if (postClosePaste) postClosePaste.onclick = () => readClipboardImageManual();
      const settingsTog = document.getElementById("templeSettingsToggleBtn");
      if (settingsTog) {
        settingsTog.onclick = () => {
          settingsOpen = !settingsOpen;
          render();
        };
      }

      // Goal Picker pills
      root.querySelectorAll("[data-temple-goal]").forEach((btn) => {
        btn.onclick = () => {
          const g = btn.dataset.templeGoal;
          const next = {
            ...templeState,
            snake: g === "farm",
            smithies: g === "smithies",
            rush: g === "rush",
            custom: g === "custom"
          };
          if (g !== "custom") customBuilderOn = false;
          commitStateChange(next, true);
        };
      });

      // Custom Layout controls
      const codeInp = document.getElementById("templeCustomCodeInput");
      if (codeInp) codeInp.oninput = () => { customCodeDraft = codeInp.value; };
      const loadCodeBtn = document.getElementById("templeLoadCodeBtn");
      if (loadCodeBtn) {
        loadCodeBtn.onclick = () => {
          const raw = (codeInp ? codeInp.value : customCodeDraft).trim();
          if (!raw) {
            customCodeError = "Paste a TS1... layout code first.";
            render();
            return;
          }
          const res = T && typeof T.readCode === "function" ? T.readCode(raw) : { error: "Layout decoder unavailable" };
          if (!res || res.error || !res.cells) {
            customCodeError = (res && res.error) || "Invalid TS1 layout code.";
            render();
            return;
          }
          customCodeError = "";
          const encoded = typeof T.encodeLayout === "function" ? T.encodeLayout(res.cells) : raw;
          customCodeDraft = encoded;
          commitStateChange({ ...templeState, custom: true, snake: false, smithies: false, rush: false, layout: encoded }, true);
          ctx.showToast("Custom TS1 layout loaded & solved!");
        };
      }
      const copyCodeBtn = document.getElementById("templeCopyCodeBtn");
      if (copyCodeBtn) {
        copyCodeBtn.onclick = () => {
          if (templeState && templeState.layout) {
            ctx.copyText(templeState.layout, "Copied TS1 layout code!");
          }
        };
      }
      const togBuilder = document.getElementById("templeToggleBuilderBtn");
      if (togBuilder) {
        togBuilder.onclick = () => {
          customBuilderOn = !customBuilderOn;
          render();
        };
      }
      const builderRoomSel = document.getElementById("templeBuilderRoomSel");
      if (builderRoomSel) {
        builderRoomSel.onchange = () => {
          customBuilderRoom = builderRoomSel.value || "garrison";
          render();
        };
      }

      // Atlas & Settings row
      root.querySelectorAll("[data-temple-atlas]").forEach((btn) => {
        btn.onclick = () => {
          const maxed = btn.dataset.templeAtlas === "1";
          commitStateChange({
            ...templeState,
            atlasReady: maxed,
            progress: maxed,
            prerogative: maxed
          }, true);
        };
      });
      const richesChk = document.getElementById("templeRichesChk");
      if (richesChk) {
        richesChk.onchange = () => {
          const next = cloneState(templeState);
          ensureOmenProps(next);
          next.omen.richesOfTheEmpire = richesChk.checked;
          commitStateChange(next, false);
        };
      }
      const protChk = document.getElementById("templeProtectedChk");
      if (protChk) {
        protChk.onchange = () => {
          const next = cloneState(templeState);
          ensureOmenProps(next);
          next.omen.protectedTreasures = protChk.checked;
          commitStateChange(next, false);
        };
      }
      const biomeSel = document.getElementById("templeBiomeSel");
      if (biomeSel) {
        biomeSel.onchange = () => {
          const next = cloneState(templeState);
          ensureOmenProps(next);
          next.omen.preferredBiome = biomeSel.value || "";
          commitStateChange(next, false);
        };
      }
      const areaSel = document.getElementById("templeAreaSel");
      if (areaSel) {
        areaSel.onchange = () => {
          const next = cloneState(templeState);
          ensureOmenProps(next);
          next.omen.areaTier = areaSel.value || "75+";
          if (next.encounter && next.encounter.kind === "console") {
            next.encounter = { ...next.encounter, area: next.omen.areaTier };
          }
          commitStateChange(next, false);
        };
      }

      // Dropzone controls
      const dz = document.getElementById("templeDropzone");
      const fileInp = document.getElementById("templeFileInput");
      const chooseBtn = document.getElementById("templeChooseImgBtn");
      if (chooseBtn && fileInp) chooseBtn.onclick = () => fileInp.click();
      if (fileInp) {
        fileInp.onchange = () => {
          const f = fileInp.files && fileInp.files[0];
          fileInp.value = "";
          if (f) handleImageBlob(f);
        };
      }
      if (dz) {
        dz.ondragover = (ev) => {
          ev.preventDefault();
          ev.stopPropagation();
          dz.classList.add("is-dragover");
        };
        dz.ondragleave = (ev) => {
          ev.preventDefault();
          ev.stopPropagation();
          dz.classList.remove("is-dragover");
        };
        dz.ondrop = (ev) => {
          ev.preventDefault();
          ev.stopPropagation();
          dz.classList.remove("is-dragover");
          const f = ev.dataTransfer && ev.dataTransfer.files && ev.dataTransfer.files[0];
          if (f) handleImageBlob(f);
        };
      }
      const pasteClipBtn = document.getElementById("templePasteClipBtn");
      if (pasteClipBtn) pasteClipBtn.onclick = () => readClipboardImageManual();
      const onbPasteBtn = document.getElementById("templeOnboardPasteBtn");
      if (onbPasteBtn) onbPasteBtn.onclick = () => readClipboardImageManual();
      const loadSampleTemple = () => {
        if (!T || typeof T.demoState !== "function") return;
        const d = ensureOmenProps(T.demoState());
        d.phase = "plan";
        selectedTileIdx = null;
        boardView = "this_turn";
        clearPendingCapture();
        commitStateChange(d, true);
        ctx.showToast("Loaded sample Vaal Temple & solved turn!");
      };
      const demoBtn = document.getElementById("templeDemoBtn");
      if (demoBtn) demoBtn.onclick = loadSampleTemple;
      const onbDemoBtn = document.getElementById("templeOnboardDemoBtn");
      if (onbDemoBtn) onbDemoBtn.onclick = loadSampleTemple;
      const undoBtn = document.getElementById("templeUndoBtn");
      if (undoBtn) {
        undoBtn.onclick = () => {
          if (!undoSnapshot) return;
          const restored = undoSnapshot;
          undoSnapshot = null;
          templeState = ensureOmenProps(restored);
          schedulePersist();
          runSolve();
          ctx.showToast("Reverted last Vaal Temple change.");
        };
      }
      const resetBtn = document.getElementById("templeResetBtn");
      if (resetBtn) {
        resetBtn.onclick = () => {
          ctx.confirmTwice(resetBtn, "Reset Temple", () => {
            if (!T || typeof T.initialState !== "function") return;
            selectedTileIdx = null;
            customBuilderOn = false;
            clearPendingCapture();
            commitStateChange(ensureOmenProps(T.initialState()), true);
            ctx.showToast("Vaal Temple reset to blank entrance.");
          });
        };
      }

      // Visual Uncertainty Review Panel
      if (pendingCapture) {
        root.querySelectorAll(".temple-rev-board").forEach((sel) => {
          sel.onchange = () => { pendingCapture.boardFixes[Number(sel.dataset.revIdx)] = sel.value; };
        });
        root.querySelectorAll(".temple-rev-conflict").forEach((chk) => {
          chk.onchange = () => { pendingCapture.conflictFixes[Number(chk.dataset.revIdx)] = chk.checked; };
        });
        root.querySelectorAll(".temple-rev-hand").forEach((sel) => {
          sel.onchange = () => { pendingCapture.handFixes[Number(sel.dataset.revIdx)] = sel.value; };
        });
        root.querySelectorAll(".temple-rev-reward").forEach((sel) => {
          sel.onchange = () => { pendingCapture.rewardFixes[Number(sel.dataset.revIdx)] = sel.value; };
        });
        root.querySelectorAll(".temple-rev-inv").forEach((sel) => {
          sel.onchange = () => { pendingCapture.invFixes[Number(sel.dataset.revIdx)] = sel.value; };
        });
        const revApply = document.getElementById("templeReviewApplyBtn");
        if (revApply) revApply.onclick = () => applyPendingCaptureReview();
        const revCancel = document.getElementById("templeReviewCancelBtn");
        if (revCancel) revCancel.onclick = () => { clearPendingCapture(); render(); };
      }

      // Board view & orientation tabs
      root.querySelectorAll("[data-temple-view]").forEach((btn) => {
        btn.onclick = () => {
          boardView = btn.dataset.templeView || "this_turn";
          render();
        };
      });
      root.querySelectorAll("[data-temple-orient]").forEach((btn) => {
        btn.onclick = () => {
          boardOrientation = btn.dataset.templeOrient === "square" ? "square" : "diamond";
          render();
        };
      });

      // Board cells click & hover
      root.querySelectorAll("[data-temple-cell]").forEach((btn) => {
        const idx = Number(btn.dataset.templeCell);
        btn.onmouseenter = () => {
          highlightedTileIdx = idx;
          syncHighlightDom();
        };
        btn.onmouseleave = () => {
          if (highlightedTileIdx === idx) {
            highlightedTileIdx = null;
            syncHighlightDom();
          }
        };
        btn.onclick = () => {
          // If Custom Layout Builder is active -> put/take room
          if (customBuilderOn && T) {
            let cells = Array.from({ length: 81 }, (_, k) => (k === ENTRANCE_IDX ? "path" : null));
            if (templeState.layout && typeof T.readCode === "function") {
              const dec = T.readCode(templeState.layout);
              if (dec && Array.isArray(dec.cells)) cells = dec.cells;
            }
            if (idx === ENTRANCE_IDX) {
              ctx.showToast("E9 Entrance stays locked.");
              return;
            }
            const res = cells[idx]
              ? (typeof T.takeRoom === "function" ? T.takeRoom(cells, idx) : { cells })
              : (typeof T.putRoom === "function" ? T.putRoom(cells, idx, customBuilderRoom) : { cells });
            if (res && res.error) {
              ctx.showToast(res.error);
              return;
            }
            if (res && res.cells && typeof T.encodeLayout === "function") {
              const code = T.encodeLayout(res.cells);
              customCodeDraft = code;
              commitStateChange({ ...templeState, layout: code }, true);
            }
            return;
          }

          // If an Encounter is active -> toggle tile in encounter.tiles (strictly guarded by T.canMark!)
          if (templeState && templeState.encounter) {
            const enc = templeState.encounter;
            const curTiles = Array.isArray(enc.tiles) ? enc.tiles.slice() : [];
            const pos = curTiles.indexOf(idx);
            if (pos >= 0) {
              curTiles.splice(pos, 1);
            } else {
              const markable = (T && typeof T.canMark === "function")
                ? T.canMark(templeState.board, enc.kind, idx)
                : (enc.kind === "console" ? !templeState.board[idx] : Boolean(templeState.board[idx]));
              if (!markable) {
                selectedTileIdx = idx;
                render();
                const insp = document.getElementById("templeTileInspector");
                if (insp) insp.scrollIntoView({ behavior: "smooth", block: "nearest" });
                return;
              }
              curTiles.push(idx);
            }
            commitStateChange({ ...templeState, encounter: { ...enc, tiles: curTiles } }, false);
            return;
          }

          selectedTileIdx = selectedTileIdx === idx ? null : idx;
          render();
          if (selectedTileIdx != null) {
            const insp = document.getElementById("templeTileInspector");
            if (insp) insp.scrollIntoView({ behavior: "smooth", block: "nearest" });
          }
        };
      });

      // Focus-linked coach cards hover & click
      root.querySelectorAll("[data-temple-focus]").forEach((el) => {
        const idx = Number(el.dataset.templeFocus);
        el.onmouseenter = () => {
          highlightedTileIdx = idx;
          syncHighlightDom();
        };
        el.onmouseleave = () => {
          if (highlightedTileIdx === idx) {
            highlightedTileIdx = null;
            syncHighlightDom();
          }
        };
        el.onclick = (ev) => {
          if (ev.target && ev.target.closest && ev.target.closest("button, select, input")) return;
          selectedTileIdx = idx;
          render();
          const insp = document.getElementById("templeTileInspector");
          if (insp) insp.scrollIntoView({ behavior: "smooth", block: "nearest" });
        };
      });

      // Quick jump from Hand Strip to Manual Hand/Bag Editor
      const openManualBtn = document.getElementById("templeOpenManualBtn");
      if (openManualBtn) {
        openManualBtn.onclick = () => {
          const det = document.getElementById("templeManualDrawer");
          if (det) {
            det.open = true;
            det.scrollIntoView({ behavior: "smooth", block: "start" });
          }
        };
      }

      // Tile Inspector & Editor controls
      const inspClose = document.getElementById("templeInspCloseBtn");
      if (inspClose) inspClose.onclick = () => { selectedTileIdx = null; render(); };

      const placeNewArchBtn = document.getElementById("templePlaceNewArchBtn");
      if (placeNewArchBtn && selectedTileIdx != null && templeState && templeState.run && T && typeof T.amendRun === "function") {
        placeNewArchBtn.onclick = () => {
          const nextRun = T.amendRun(templeState.run, templeState.board, selectedTileIdx, T.tile("architect"));
          commitStateChange({ ...templeState, run: nextRun }, true);
          ctx.showToast(`Placed respawned Architect at ${fmtCoord(selectedTileIdx)}.`);
        };
      }

      const markLostBtn = document.getElementById("templeMarkLostBtn");
      if (markLostBtn && selectedTileIdx != null && templeState && templeState.run && T && typeof T.amendRun === "function") {
        markLostBtn.onclick = () => {
          const nextRun = T.amendRun(templeState.run, templeState.board, selectedTileIdx, null);
          commitStateChange({ ...templeState, run: nextRun }, true);
        };
      }
      const restoreTileBtn = document.getElementById("templeRestoreTileBtn");
      if (restoreTileBtn && selectedTileIdx != null && templeState && templeState.run && T && typeof T.restoreRunTile === "function") {
        restoreTileBtn.onclick = () => {
          const nextRun = T.restoreRunTile(templeState, selectedTileIdx);
          commitStateChange({ ...templeState, run: nextRun }, true);
        };
      }

      const editRoomSel = document.getElementById("templeEditRoomSel");
      const editApplyBtn = document.getElementById("templeEditApplyBtn");
      const editClearBtn = document.getElementById("templeEditClearBtn");
      if (editRoomSel) {
        editRoomSel.onchange = () => {
          // Apply immediately on room type switch so tier/mask controls refresh cleanly
          const rid = editRoomSel.value;
          const cap = (templeState.atlasReady || templeState.progress) ? 4 : 3;
          const card = rid ? { id: rid, t: 1, mask: 15 } : null;
          const edited = T.editTile(templeState.board, selectedTileIdx, card, cap);
          const nextBoard = Array.isArray(edited) ? edited : (edited && edited.board ? edited.board : templeState.board);
          const nextPhase = templeState.phase === "setup" && nextBoard.some((c, k) => k !== ENTRANCE_IDX && c) ? "plan" : templeState.phase;
          commitStateChange({ ...templeState, board: nextBoard, phase: nextPhase }, true);
        };
      }
      if (editApplyBtn && selectedTileIdx != null) {
        editApplyBtn.onclick = () => {
          const rid = editRoomSel ? editRoomSel.value : "";
          const tierEl = document.getElementById("templeEditTierSel");
          const maskEl = document.getElementById("templeEditMaskSel");
          const lockEl = document.getElementById("templeEditLockedChk");
          const quipEl = document.getElementById("templeEditQuipChk");
          const convEl = document.getElementById("templeEditConvChk");
          const cap = (templeState.atlasReady || templeState.progress) ? 4 : 3;
          let card = null;
          if (rid) {
            card = {
              id: rid,
              t: tierEl ? Number(tierEl.value || 1) : 1,
              mask: maskEl ? Number(maskEl.value || 15) : 15,
              locked: Boolean(lockEl && lockEl.checked)
            };
            if (quipEl && quipEl.checked) card.upgraded = true;
            if (rid === "path" && convEl && convEl.checked) card.converted = true;
          }
          const edited = T.editTile(templeState.board, selectedTileIdx, card, cap);
          const nextBoard = Array.isArray(edited) ? edited : (edited && edited.board ? edited.board : templeState.board);
          const nextPhase = templeState.phase === "setup" && nextBoard.some((c, k) => k !== ENTRANCE_IDX && c) ? "plan" : templeState.phase;
          commitStateChange({ ...templeState, board: nextBoard, phase: nextPhase }, true);
        };
      }
      if (editClearBtn && selectedTileIdx != null) {
        editClearBtn.onclick = () => {
          const cap = (templeState.atlasReady || templeState.progress) ? 4 : 3;
          const edited = T.editTile(templeState.board, selectedTileIdx, null, cap);
          const nextBoard = Array.isArray(edited) ? edited : (edited && edited.board ? edited.board : templeState.board);
          commitStateChange({ ...templeState, board: nextBoard }, true);
        };
      }

      // Inline Room Medallion buttons (Estazunti & Hayoxi)
      root.querySelectorAll(".temple-room-med-extra").forEach((b) => {
        b.onclick = (ev) => {
          ev.stopPropagation();
          const ti = Number(b.dataset.rmTile);
          if (!T || !currentPlan || typeof T.recordRoomMedallion !== "function") return;
          const res = T.recordRoomMedallion(templeState, currentPlan, "extra", ti);
          if (res && res.patch) {
            commitStateChange({ ...templeState, ...res.patch }, true);
            ctx.showToast(`Applied Estazunti (+1 Architect Reward) on ${fmtCoord(ti)}!`);
          }
        };
      });
      root.querySelectorAll(".temple-room-med-hayoxi").forEach((b) => {
        b.onclick = (ev) => {
          ev.stopPropagation();
          const ti = Number(b.dataset.rmTile);
          const sel = root.querySelector(`.temple-hayoxi-sel[data-rm-tile="${ti}"]`);
          const picked = sel ? sel.value : "";
          if (!T || !currentPlan || !picked || typeof T.recordRoomMedallion !== "function") return;
          const res = T.recordRoomMedallion(templeState, currentPlan, "reward", ti, picked);
          if (res && res.patch) {
            commitStateChange({ ...templeState, ...res.patch }, true);
            ctx.showToast(`Rerolled ${fmtCoord(ti)} into ${roomName(picked)}!`);
          }
        };
      });

      // Phase 1 Turn Actions
      const doneBtn = document.getElementById("templeDoneInGameBtn");
      if (doneBtn) {
        doneBtn.onclick = () => {
          if (!T || !currentPlan || typeof T.recordPlan !== "function") return;
          let stWork = templeState;
          let planWork = currentPlan;
          // Auto-apply advised Estazunti (+1 Architect Reward) if player didn't click Mark Applied separately
          if (typeof T.roomMedallions === "function" && typeof T.recordRoomMedallion === "function") {
            const extraAct = T.roomMedallions(stWork, planWork).find(a => a.item === "extra");
            if (extraAct) {
              const applied = T.recordRoomMedallion(stWork, planWork, "extra", extraAct.i);
              if (applied && applied.patch && applied.plan) {
                stWork = { ...stWork, ...applied.patch };
                planWork = applied.plan;
              }
            }
          }
          const patch = T.recordPlan(stWork, planWork, false);
          if (!patch) {
            ctx.showToast("Could not commit turn — check for exposed Royal Access.");
            return;
          }
          boardView = "after_run";
          commitStateChange({ ...stWork, ...patch }, true);
          ctx.showToast("Turn recorded! Enter the Temple, then paste a Console screenshot when back.");
        };
      }
      const rerollDoneBtn = document.getElementById("templeRerollDoneBtn");
      if (rerollDoneBtn) {
        rerollDoneBtn.onclick = () => {
          if (!T || !currentPlan || typeof T.recordPlan !== "function") return;
          const patch = T.recordPlan(templeState, currentPlan, true);
          if (patch) {
            commitStateChange({ ...templeState, ...patch }, true);
            ctx.showToast("Puhuarte reroll recorded — paste or enter your new hand cards!");
          }
        };
      }
      const skipRerollBtn = document.getElementById("templeSkipRerollBtn");
      if (skipRerollBtn) {
        skipRerollBtn.onclick = () => {
          commitStateChange({ ...templeState, skipReroll: true }, false);
        };
      }
      const exposedBtn = document.getElementById("templeExposedRunBtn");
      if (exposedBtn) {
        exposedBtn.onclick = () => {
          if (!T || typeof T.recordExposedRun !== "function") return;
          const patch = T.recordExposedRun(templeState);
          if (patch) {
            boardView = "after_run";
            commitStateChange({ ...templeState, ...patch }, true);
          }
        };
      }
      const openArchConsole = () => {
        if (!T || typeof T.newEncounter !== "function") return;
        justFinishedConsole = false;
        const enc = T.newEncounter("console", templeState.atlasReady);
        if (templeState.omen && templeState.omen.areaTier) enc.area = templeState.omen.areaTier;
        if (typeof T.pool === "function" && !T.pool(templeState.board, enc).length) {
          enc.coldPaste = true;
        }
        boardView = "current";
        commitStateChange({ ...templeState, encounter: enc }, true);
      };
      const archBtn = document.getElementById("templeArchDefeatedBtn");
      if (archBtn) archBtn.onclick = openArchConsole;
      const altarBtn = document.getElementById("templeAltarOpenBtn");
      if (altarBtn) {
        altarBtn.onclick = () => {
          if (!T || typeof T.newEncounter !== "function") return;
          const enc = T.newEncounter("altar", templeState.atlasReady);
          commitStateChange({ ...templeState, encounter: enc }, true);
        };
      }
      const runKilledArch = document.getElementById("templeRunKilledArchBtn");
      if (runKilledArch) runKilledArch.onclick = openArchConsole;
      const runOpenCon = document.getElementById("templeRunOpenConsoleBtn");
      if (runOpenCon) runOpenCon.onclick = openArchConsole;

      const runSkipArch = document.getElementById("templeRunSkippedArchBtn");
      if (runSkipArch && templeState && templeState.run) {
        runSkipArch.onclick = () => {
          commitStateChange({ ...templeState, run: { ...templeState.run, step: "update", architectDefeated: false } }, false);
        };
      }
      const runKilledAtziri = document.getElementById("templeRunKilledAtziriBtn");
      if (runKilledAtziri && T && typeof T.initialState === "function") {
        runKilledAtziri.onclick = () => {
          const fresh = ensureOmenProps(T.initialState(templeState.omen));
          fresh.atlasReady = templeState.atlasReady;
          fresh.progress = templeState.progress;
          fresh.prerogative = templeState.prerogative;
          fresh.snake = templeState.snake;
          fresh.smithies = templeState.smithies;
          fresh.rush = templeState.rush;
          fresh.custom = templeState.custom;
          fresh.layout = templeState.layout;
          fresh.inventory = (templeState.inventory || []).slice();
          boardView = "this_turn";
          selectedTileIdx = null;
          commitStateChange(fresh, true);
          ctx.showToast("Atziri defeated! Fresh Temple ready — paste your next Console screenshot.");
        };
      }
      const runSkipAtziri = document.getElementById("templeRunSkippedAtziriBtn");
      if (runSkipAtziri && templeState && templeState.run) {
        runSkipAtziri.onclick = () => {
          commitStateChange({ ...templeState, run: { ...templeState.run, step: "update", atziri: false } }, false);
        };
      }
      const runFinish = document.getElementById("templeRunFinishBtn");
      if (runFinish && templeState && templeState.run && T && typeof T.runLayout === "function" && typeof T.completeRun === "function") {
        runFinish.onclick = () => {
          const rl = T.runLayout(templeState);
          const patch = T.completeRun(templeState, rl.board);
          justFinishedConsole = false;
          boardView = "this_turn";
          commitStateChange({ ...templeState, ...patch }, true);
          ctx.showToast("Run synced! Ready for your next turn at the Console.");
        };
      }

      // Encounter buttons
      const cancelEnc = document.getElementById("templeCancelEncounterBtn");
      if (cancelEnc) cancelEnc.onclick = () => commitStateChange({ ...templeState, encounter: null }, false);
      const clearEncTiles = document.getElementById("templeClearEncTilesBtn");
      if (clearEncTiles && templeState && templeState.encounter) {
        clearEncTiles.onclick = () => commitStateChange({ ...templeState, encounter: { ...templeState.encounter, tiles: [] } }, false);
      }
      root.querySelectorAll(".temple-enc-add-card").forEach((b) => {
        b.onclick = () => {
          const enc = templeState.encounter;
          if (!enc) return;
          const rid = b.dataset.encRid;
          const cards = [...(enc.cards || []), { id: rid }].slice(0, 12);
          commitStateChange({ ...templeState, encounter: { ...enc, cards } }, false);
        };
      });
      root.querySelectorAll(".temple-enc-rem-card").forEach((b) => {
        b.onclick = () => {
          const enc = templeState.encounter;
          if (!enc) return;
          const ci = Number(b.dataset.encCidx);
          const cards = (enc.cards || []).filter((_, k) => k !== ci);
          const picks = Array.isArray(enc.picks)
            ? enc.picks.filter((p) => p !== ci).map((p) => (p > ci ? p - 1 : p))
            : [];
          commitStateChange({ ...templeState, encounter: { ...enc, cards, picks } }, false);
        };
      });
      root.querySelectorAll(".temple-enc-opt-add").forEach((b) => {
        b.onclick = (ev) => {
          ev.stopPropagation();
          const enc = templeState.encounter;
          if (!enc) return;
          const idx = Number(b.dataset.encOptIdx);
          const picks = Array.isArray(enc.picks) ? enc.picks.slice() : [];
          if (!picks.includes(idx)) picks.push(idx);
          commitStateChange({ ...templeState, encounter: { ...enc, picks } }, false);
        };
      });
      root.querySelectorAll(".temple-enc-opt-rem").forEach((b) => {
        b.onclick = (ev) => {
          ev.stopPropagation();
          const enc = templeState.encounter;
          if (!enc) return;
          const idx = Number(b.dataset.encOptIdx);
          const picks = (Array.isArray(enc.picks) ? enc.picks : []).filter((p) => p !== idx);
          commitStateChange({ ...templeState, encounter: { ...enc, picks } }, false);
        };
      });
      const applyEncBtn = document.getElementById("templeApplyEncounterBtn");
      if (applyEncBtn && templeState && templeState.encounter && T && typeof T.applyEncounter === "function") {
        applyEncBtn.onclick = () => {
          const isCon = templeState.encounter.kind === "console";
          const ep = solveActiveEncounter();
          const targetBoard = (ep && Array.isArray(ep.board)) ? ep.board : templeState.board;
          const patch = T.applyEncounter(templeState, targetBoard);
          justFinishedConsole = isCon;
          boardView = "after_run";
          commitStateChange({ ...templeState, ...patch }, true);
          ctx.showToast(isCon ? "Xipocado's Console rewards applied! Exit Console & finish clearing your Temple." : "Altar sacrifice applied!");
        };
      }

      // Unique Lookup buttons + Enter key
      root.querySelectorAll(".temple-unique-btn").forEach((b) => {
        b.onclick = () => {
          const inp = document.getElementById(b.dataset.uidSrc);
          runUniqueLookup(inp ? inp.value : uniqueQuery);
        };
      });
      root.querySelectorAll(".temple-unique-input").forEach((inp) => {
        inp.oninput = () => { uniqueQuery = inp.value; };
        inp.onkeydown = (ev) => {
          if (ev.key === "Enter") {
            ev.preventDefault();
            runUniqueLookup(inp.value);
          }
        };
      });
      root.querySelectorAll(".temple-open-url-btn").forEach((b) => {
        b.onclick = () => {
          const u = b.dataset.url;
          if (u) ctx.openExternalUrl(u);
        };
      });

      // Manual Hand & Medallion Tray controls
      root.querySelectorAll(".temple-add-hand").forEach((b) => {
        b.onclick = () => {
          const rid = b.dataset.addRoom;
          if (!rid || (templeState.hand || []).length >= 12) return;
          const nextHand = [...(templeState.hand || []), { id: rid, t: 1, mask: 15 }];
          const nextPhase = templeState.phase === "setup" ? "plan" : templeState.phase;
          commitStateChange({ ...templeState, hand: nextHand, phase: nextPhase }, true);
        };
      });
      root.querySelectorAll(".temple-add-path").forEach((b) => {
        b.onclick = () => {
          const mask = Number(b.dataset.addMask || 15);
          if ((templeState.hand || []).length >= 12) return;
          const nextHand = [...(templeState.hand || []), { id: "path", t: 1, mask }];
          const nextPhase = templeState.phase === "setup" ? "plan" : templeState.phase;
          commitStateChange({ ...templeState, hand: nextHand, phase: nextPhase }, true);
        };
      });
      root.querySelectorAll(".temple-rem-hand").forEach((b) => {
        b.onclick = () => {
          const hi = Number(b.dataset.handIdx);
          const nextHand = (templeState.hand || []).filter((_, k) => k !== hi);
          commitStateChange({ ...templeState, hand: nextHand }, true);
        };
      });
      const clrHand = document.getElementById("templeClearHandBtn");
      if (clrHand) clrHand.onclick = () => commitStateChange({ ...templeState, hand: [] }, true);

      root.querySelectorAll(".temple-add-med").forEach((b) => {
        b.onclick = () => {
          const mk = b.dataset.addMed;
          if (!mk || (templeState.inventory || []).length >= 6) return;
          commitStateChange({ ...templeState, inventory: [...(templeState.inventory || []), mk] }, true);
        };
      });
      const uroSel = document.getElementById("templeUromotiSel");
      if (uroSel) uroSel.onchange = () => { uromotiRoomPick = uroSel.value; };
      const addUro = document.getElementById("templeAddUromotiBtn");
      if (addUro) {
        addUro.onclick = () => {
          if ((templeState.inventory || []).length >= 6) return;
          const rid = uroSel ? uroSel.value : uromotiRoomPick;
          if (!rid) return;
          commitStateChange({ ...templeState, inventory: [...(templeState.inventory || []), `add:${rid}`] }, true);
        };
      }
      root.querySelectorAll(".temple-rem-inv").forEach((b) => {
        b.onclick = () => {
          const ii = Number(b.dataset.invIdx);
          const nextInv = (templeState.inventory || []).filter((_, k) => k !== ii);
          commitStateChange({ ...templeState, inventory: nextInv }, true);
        };
      });
      const clrInv = document.getElementById("templeClearInvBtn");
      if (clrInv) clrInv.onclick = () => commitStateChange({ ...templeState, inventory: [] }, true);

      const wsAct = document.getElementById("templeWsActiveInput");
      const wsTgt = document.getElementById("templeWsTargetInput");
      const updateWs = () => {
        const active = Math.max(0, Math.min(8, Number((wsAct && wsAct.value) || 0)));
        const target = Math.max(0, Math.min(8, Number((wsTgt && wsTgt.value) || 0)));
        const rem = (templeState.waystones && templeState.waystones.remaining) || 10;
        commitStateChange({ ...templeState, waystones: { active, target, remaining: rem } }, false);
      };
      if (wsAct) wsAct.onchange = updateWs;
      if (wsTgt) wsTgt.onchange = updateWs;

      // Refresh Economy button
      const refEcon = document.getElementById("templeRefreshEconBtn");
      if (refEcon) refEcon.onclick = () => fetchEconomy(true);
    }

    // -----------------------------------------------------------------------
    // Public Module Hooks (called from app.js Tools Drawer lifecycle)
    // -----------------------------------------------------------------------
    async function onTabActivated() {
      isActive = true;
      window.addEventListener("paste", handleGlobalPaste);
      render();
      try {
        await ensureBridge();
      } catch (_) {
        render();
        return;
      }
      if (!initialized) {
        initialized = true;
        await Promise.all([loadPersistedState(), fetchEconomy(false, false)]);
      } else {
        fetchEconomy(false, true);
      }
      await runSolve();
    }

    function onTabDeactivated() {
      isActive = false;
      window.removeEventListener("paste", handleGlobalPaste);
    }

    return {
      onTabActivated,
      onTabDeactivated,
      handleImageBlob,
      render,
      getState: () => templeState
    };
  };
})();
