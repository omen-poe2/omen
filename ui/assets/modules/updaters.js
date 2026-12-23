/* ==========================================================================
   Omen — PoB2 Runtime, Trade 2 Data & Signed Desktop App Auto-Updater
   ========================================================================== */
(() => {
  "use strict";
  window.OmenModules = window.OmenModules || {};

  window.OmenModules.createUpdaters = function createUpdaters(ctx) {
    // v7.1 Signed Desktop App Auto-Updater (Tauri v2 Ed25519 + GitHub Releases)
    const OMEN_RELEASES_URL = "https://github.com/omen-poe2/omen/releases/latest";
    let appUpdateInfo = null;
    let appUpdateBusy = false;
    let appUpdateInstalling = false;
    let appUpdateCheckedAt = "";
    let appUpdateLastCheckedMs = 0;
    let appUpdateError = "";
    let appUpdateDismissedVer = "";
    let appUpdateNotifiedVer = "";
    let appUpdateShowNotes = false;
    let appUpdateProgress = null;

    // v5.2 Pass 2/4: 1-Click PoB2 Runtime & Trade 2 Data Updater state
    let pobUpdateStatus = null;
    let pobUpdateBusy = false;
    let pobUpdateModeLabel = "";
    let pobUpdateLastMsg = "";
    let pobUpdateError = "";

    async function fetchPobUpdateStatus(checkRemote = false) {
      if (!ctx.isLocalBridge) return;
      if (checkRemote) {
        pobUpdateBusy = true;
        pobUpdateModeLabel = "Checking GitHub…";
        pobUpdateError = "";
        renderPobUpdaterCard();
      }
      try {
        const url = checkRemote ? "/api/pob/update-status?checkRemote=1" : "/api/pob/update-status";
        const res = await (await ctx.apiFetch(url, { cache: "no-store" })).json();
        if (res && res.ok) {
          pobUpdateStatus = res;
          if (checkRemote && res.error) pobUpdateError = res.error;
          else if (checkRemote && res.remote) {
            pobUpdateLastMsg = res.remote.updateAvailable
              ? `Update available: upstream PoB2 ${res.remote.shortCommit} (${res.remote.subject || "new commits"})`
              : `PoB2 engine is up to date (${res.remote.shortCommit})!`;
            ctx.showToast(pobUpdateLastMsg);
          }
        } else if (checkRemote) {
          pobUpdateError = (res && res.error) || "Update status check returned an error";
        }
      } catch (e) {
        if (checkRemote) pobUpdateError = String(e || "Update check failed");
      } finally {
        if (checkRemote) {
          pobUpdateBusy = false;
          pobUpdateModeLabel = "";
        }
        renderPobUpdaterCard();
      }
    }

    async function triggerPobRuntimeUpdate(mode) {
      if (!ctx.isLocalBridge || pobUpdateBusy) return;
      pobUpdateBusy = true;
      pobUpdateError = "";
      pobUpdateLastMsg = "";
      pobUpdateModeLabel = mode === "trade_only"
        ? "Refreshing official Trade 2 catalogs & league prices…"
        : "Streaming upstream PoB2 + normalizing Lua + verifying LuaJIT boot (may take ~30–90s)…";
      renderPobUpdaterCard();
      try {
        const res = await (await ctx.apiFetch("/api/pob/update", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ mode })
        })).json();
        if (res && res.ok) {
          pobUpdateLastMsg = mode === "trade_only"
            ? `Refreshed ${res.tradeStatEntries.toLocaleString()} Trade 2 stats & ${res.league} prices (${(res.elapsedMs / 1000).toFixed(1)}s)`
            : `Updated PoB2 to ${res.commit} (${res.luaFileCount} Lua files, ${res.tradeStatEntries.toLocaleString()} Trade 2 stats) in ${(res.elapsedMs / 1000).toFixed(1)}s!`;
          ctx.invalidatePobCaches();
          // Gate #4 L11: await pollPobCharacterSheet first so pobEngineStatus.reloadGen is updated before refreshTreeAtlas!
          await ctx.pollPobCharacterSheet(false);
          await Promise.all([
            ctx.refreshTreeAtlas(true),
            fetchPobUpdateStatus(false),
            ctx.apiFetch("/api/league", { cache: "no-store" }).then(r => r.json()).then(lgRes => {
              if (lgRes && lgRes.league) {
                if (lgRes.divinePrice > 0) ctx.liveDivinePrice = Number(lgRes.divinePrice);
                const lp = document.getElementById("leaguePill");
                if (lp) {
                  lp.style.display = "inline-flex";
                  lp.innerHTML = `${(window.ARC_ICONS && window.ARC_ICONS.coin) || ""}<span>1 Div = ${Math.round(lgRes.divinePrice)} Ex</span>`;
                }
              }
            }).catch(() => {})
          ]);
          ctx.showToast(pobUpdateLastMsg);
        } else {
          pobUpdateError = (res && res.error) || "PoB2 runtime update failed";
          ctx.showToast(`Update failed: ${pobUpdateError}`);
        }
      } catch (e) {
        pobUpdateError = String(e || "Update request failed");
        ctx.showToast(`Update failed: ${pobUpdateError}`);
      } finally {
        pobUpdateBusy = false;
        pobUpdateModeLabel = "";
        renderPobUpdaterCard();
      }
    }

    async function triggerPobRuntimeRollback() {
      if (!ctx.isLocalBridge || pobUpdateBusy) return;
      pobUpdateBusy = true;
      pobUpdateError = "";
      pobUpdateModeLabel = "Rolling back to shipped bundled PoB2 runtime…";
      renderPobUpdaterCard();
      try {
        const res = await (await ctx.apiFetch("/api/pob/rollback", { method: "POST" })).json();
        if (res && res.ok) {
          pobUpdateStatus = res;
          pobUpdateLastMsg = `Rolled back to bundled PoB2 runtime (${res.commit || "shipped"})!`;
          ctx.invalidatePobCaches();
          await ctx.pollPobCharacterSheet(false);
          await ctx.refreshTreeAtlas(true);
          ctx.showToast(pobUpdateLastMsg);
        } else {
          pobUpdateError = (res && res.error) || "Rollback failed";
          ctx.showToast(`Rollback failed: ${pobUpdateError}`);
        }
      } catch (e) {
        pobUpdateError = String(e || "Rollback request failed");
        ctx.showToast(`Rollback failed: ${pobUpdateError}`);
      } finally {
        pobUpdateBusy = false;
        pobUpdateModeLabel = "";
        renderPobUpdaterCard();
      }
    }

    function renderPobUpdaterCard() {
      const card = document.getElementById("pobUpdaterCard");
      if (!card) return;
      // Gate #5 M2: Preserve active Rollback confirmation state ("Sure?") across background refreshes!
      const rbExisting = document.getElementById("pobRollbackBtn");
      if (rbExisting && rbExisting.dataset.confirming === "1" && !pobUpdateBusy) return;
      const st = pobUpdateStatus || {};
      const eng = ctx.pobEngineStatus;
      const liveSt = ctx.liveStatusInfo;
      const treeData = ctx.liveTreeData;
      // Gate #4 M8: prefer authoritative boolean from /api/pob/update-status or /api/pob/rollback!
      const usingOverride = typeof st.usingUserOverride === "boolean"
        ? st.usingUserOverride
        : Boolean(eng.usingUserOverride);
      const isBusyNow = pobUpdateBusy || Boolean(st.updateInProgress);
      const commitTxt = st.commit || eng.pobCommit || "1.0";
      const tvTxt = String(st.treeVersion || eng.treeVersion || "1_0").replace(/_/g, ".");
      const statsCount = st.tradeStatCount || eng.tradeStatCount || 0;
      const leagueTxt = st.league || (liveSt && liveSt.league) || "Auto-detected";
      const syncedTxt = st.syncedAtUtc ? st.syncedAtUtc.replace("T", " ").slice(0, 16) + " UTC" : "Bundled";
      const atlasCount = (treeData && treeData.fullAtlas && Array.isArray(treeData.nodes))
        ? `${treeData.nodes.length.toLocaleString()} nodes`
        : "Full Atlas";

      let remoteHtml = "";
      if (st.remote) {
        const r = st.remote;
        remoteHtml = `<div class="updater-remote-box ${r.updateAvailable ? "has-update" : "up-to-date"}">
          <div style="display:flex;justify-content:space-between;align-items:center;gap:8px;flex-wrap:wrap;">
            <span><b>Upstream PathOfBuilding-PoE2:</b> <code>${ctx.escHtml(r.shortCommit)}</code> · ${ctx.escHtml(r.subject || "Latest dev commit")}</span>
            <span class="pill ${r.updateAvailable ? "pill-amber" : "pill-green"} pill-xs">${r.updateAvailable ? "Update Available" : `${ctx.ico("check")} Up to Date`}</span>
          </div>
        </div>`;
      }

      const msgHtml = pobUpdateBusy
        ? `<div class="subbox" style="margin-bottom:10px;border-color:var(--border-brass);color:var(--gold-bright);">${ctx.ico("clock")} ${ctx.escHtml(pobUpdateModeLabel || "Working…")}</div>`
        : (pobUpdateError
          ? `<div class="pob-warn-box" style="margin-bottom:10px;">${ctx.ico("warn")} ${ctx.escHtml(pobUpdateError)}</div>`
          : (pobUpdateLastMsg ? `<div class="subbox" style="margin-bottom:10px;border-color:var(--sage);color:var(--sage-bright);">${ctx.ico("check")} ${ctx.escHtml(pobUpdateLastMsg)}</div>` : ""));

      card.innerHTML = `
        <div class="card-hdr">
          <div class="hdr-left">
            <span class="card-title">PoB2 Engine &amp; Official Trade 2 Data Updater</span>
            <span class="pill ${usingOverride ? "pill-green" : "pill-amber"} pill-xs">${usingOverride ? "User Updated Runtime" : "Bundled Runtime"}</span>
          </div>
          <span class="dim" style="font-size:11px;">100% User-Triggered · Pre-Flight LuaJIT Verified · Safe Rollback</span>
        </div>
        <div class="updater-meta-grid num">
          <div class="stat-tile"><div class="stat-tile-lbl">PoB2 Commit</div><div class="stat-tile-val" style="font-size:14px;">${ctx.escHtml(commitTxt)}</div></div>
          <div class="stat-tile"><div class="stat-tile-lbl">Passive Atlas</div><div class="stat-tile-val" style="font-size:14px;">v${ctx.escHtml(tvTxt)} · ${ctx.escHtml(atlasCount)}</div></div>
          <div class="stat-tile"><div class="stat-tile-lbl">Trade 2 Stats</div><div class="stat-tile-val" style="font-size:14px;">${statsCount ? statsCount.toLocaleString() : "—"}</div></div>
          <div class="stat-tile"><div class="stat-tile-lbl">League · Synced</div><div class="stat-tile-val" style="font-size:12px;">${ctx.escHtml(leagueTxt)}<div class="dim" style="font-size:10px;font-weight:400;">${ctx.escHtml(syncedTxt)}</div></div></div>
        </div>
        ${remoteHtml}
        ${msgHtml}
        <div class="updater-actions-row">
          <button id="pobCheckUpdateBtn" class="btn btn-sm" type="button" ${isBusyNow ? "disabled" : ""}>Check for Updates</button>
          <button id="pobUpdateTradeBtn" class="btn btn-sm btn-blue" type="button" ${isBusyNow ? "disabled" : ""} title="Fast (~2s): refresh official Trade 2 stats, items &amp; live league currency ratios">Refresh Trade 2 &amp; League</button>
          <button id="pobUpdateFullBtn" class="btn btn-sm btn-brass" type="button" ${isBusyNow ? "disabled" : ""} title="Download latest PathOfBuilding-PoE2 + Trade 2 schemas, verify LuaJIT boot, and hot-reload">Update PoB2 + Trade 2</button>
          ${usingOverride && st.bundledAvailable !== false ? `<button id="pobRollbackBtn" class="btn btn-sm btn-ghost" type="button" ${isBusyNow ? "disabled" : ""} title="Click twice to revert to shipped bundled runtime">Rollback to Bundled</button>` : ""}
        </div>
      `;

      const chkBtn = document.getElementById("pobCheckUpdateBtn");
      if (chkBtn) chkBtn.onclick = () => fetchPobUpdateStatus(true);
      const trBtn = document.getElementById("pobUpdateTradeBtn");
      if (trBtn) trBtn.onclick = () => triggerPobRuntimeUpdate("trade_only");
      const fullBtn = document.getElementById("pobUpdateFullBtn");
      if (fullBtn) fullBtn.onclick = () => triggerPobRuntimeUpdate("full");
      const rbBtn = document.getElementById("pobRollbackBtn");
      if (rbBtn) rbBtn.onclick = (e) => ctx.confirmTwice(e.currentTarget, "Rollback to Bundled", () => triggerPobRuntimeRollback());
      syncToolsUpdateDot();
    }

    function syncToolsUpdateDot() {
      const updDot = document.getElementById("toolsUpdateDot");
      const hasPobUpd = Boolean(pobUpdateStatus && pobUpdateStatus.remote && pobUpdateStatus.remote.updateAvailable);
      const hasAppUpd = Boolean(appUpdateInfo && appUpdateInfo.available && appUpdateInfo.version);
      if (updDot) updDot.style.display = (hasPobUpd || hasAppUpd) ? "block" : "none";
      renderAppUpdateBanner();
    }

    function formatUpdateProgressText() {
      const p = appUpdateProgress;
      const ver = (p && p.version) || (appUpdateInfo && appUpdateInfo.version) || "";
      const verTag = ver ? `v${ver}` : "update";
      if (!p) return `Downloading signed ${verTag}…`;
      if (p.phase === "restarting") return `Installed ${verTag} — restarting Omen…`;
      if (p.phase === "installing") return `Verifying Ed25519 signature & installing ${verTag}…`;
      const dlMb = p.downloaded ? (Number(p.downloaded) / (1024 * 1024)).toFixed(1) : "0.0";
      if (p.total && Number(p.total) > 0) {
        const totMb = (Number(p.total) / (1024 * 1024)).toFixed(1);
        const pct = Math.max(0, Math.min(100, Number(p.pct || 0)));
        return `Downloading ${verTag} — ${pct}% (${dlMb} / ${totMb} MB)…`;
      }
      return `Downloading ${verTag} (${dlMb} MB)…`;
    }

    function renderAppUpdateBanner() {
      const banner = document.getElementById("appUpdateBanner");
      const hdrBtn = document.getElementById("headerUpdateBtn");
      const hdrLbl = document.getElementById("headerUpdateLabel");
      const hasUpdate = Boolean(appUpdateInfo && appUpdateInfo.available && appUpdateInfo.version);
      const nextVer = hasUpdate ? String(appUpdateInfo.version) : "";
      const curVer = (appUpdateInfo && appUpdateInfo.currentVersion) || (ctx.liveStatusInfo && ctx.liveStatusInfo.version) || "—";

      if (hdrBtn) {
        if (hasUpdate || appUpdateInstalling) {
          hdrBtn.style.display = "inline-flex";
          hdrBtn.classList.toggle("installing", appUpdateInstalling);
          if (hdrLbl) {
            hdrLbl.textContent = appUpdateInstalling
              ? "Updating…"
              : `Update v${nextVer}`;
          }
          hdrBtn.onclick = () => {
            if (appUpdateInstalling) return;
            if (appUpdateDismissedVer === nextVer) {
              appUpdateDismissedVer = "";
            } else {
              appUpdateShowNotes = !appUpdateShowNotes;
            }
            renderAppUpdateBanner();
          };
        } else {
          hdrBtn.style.display = "none";
        }
      }

      if (!banner) return;
      const showBanner = appUpdateInstalling || (hasUpdate && appUpdateDismissedVer !== nextVer);
      if (!showBanner) {
        banner.style.display = "none";
        banner.innerHTML = "";
        return;
      }

      banner.style.display = "block";
      if (appUpdateInstalling) {
        const pct = (appUpdateProgress && typeof appUpdateProgress.pct === "number")
          ? Math.max(4, Math.min(100, appUpdateProgress.pct))
          : 12;
        banner.innerHTML = `
          <div class="app-update-inner">
            <div class="app-update-left">
              <span class="pill pill-amber pill-xs">Updating</span>
              <span class="app-update-msg">${ctx.escHtml(formatUpdateProgressText())}</span>
            </div>
            <div class="app-update-progress-wrap" aria-label="Update download progress">
              <div class="app-update-progress-track">
                <div class="app-update-progress-fill" style="width:${pct}%;"></div>
              </div>
            </div>
          </div>
        `;
        return;
      }

      const rawNotes = String((appUpdateInfo && appUpdateInfo.body) || "").trim();
      const firstLine = rawNotes
        ? rawNotes.split(/\r?\n/).map(s => s.trim()).find(Boolean) || ""
        : "";
      const shortNote = firstLine.length > 135 ? `${firstLine.slice(0, 132)}…` : firstLine;
      const errLine = appUpdateError
        ? `<div class="app-update-err">${ctx.ico("warn")} ${ctx.escHtml(appUpdateError)}</div>`
        : "";
      const notesBlock = (appUpdateShowNotes && rawNotes)
        ? `<div class="app-update-notes-box">${ctx.escHtml(rawNotes.slice(0, 900))}</div>`
        : "";

      banner.innerHTML = `
        <div class="app-update-inner">
          <div class="app-update-left">
            <span class="pill pill-brass pill-xs">Update Ready</span>
            <span class="app-update-msg">
              <b>Omen v${ctx.escHtml(nextVer)}</b> is available <span class="dim num">(current v${ctx.escHtml(curVer)})</span>${shortNote ? ` — <span class="app-update-preview">${ctx.escHtml(shortNote)}</span>` : ""}
            </span>
          </div>
          <div class="app-update-actions">
            <button id="bannerInstallUpdateBtn" class="btn btn-sm btn-brass" type="button">${ctx.ico("arrowUp")} Update &amp; Restart</button>
            ${rawNotes ? `<button id="bannerNotesToggleBtn" class="btn btn-sm btn-ghost" type="button">${appUpdateShowNotes ? "Hide Notes" : "What's New"}</button>` : ""}
            ${appUpdateError ? `<button id="bannerReleasesBtn" class="btn btn-sm btn-ghost" type="button">Download Installer ↗</button>` : ""}
            <button id="bannerDismissUpdateBtn" class="btn btn-sm btn-ghost" type="button" title="Hide banner for now — Update button stays in the top bar">Later</button>
          </div>
        </div>
        ${errLine}
        ${notesBlock}
      `;

      const instBtn = document.getElementById("bannerInstallUpdateBtn");
      if (instBtn) instBtn.onclick = () => installAppUpdate();
      const notesBtn = document.getElementById("bannerNotesToggleBtn");
      if (notesBtn) notesBtn.onclick = () => { appUpdateShowNotes = !appUpdateShowNotes; renderAppUpdateBanner(); };
      const relBtn = document.getElementById("bannerReleasesBtn");
      if (relBtn) relBtn.onclick = () => ctx.openExternalUrl(OMEN_RELEASES_URL);
      const disBtn = document.getElementById("bannerDismissUpdateBtn");
      if (disBtn) disBtn.onclick = () => { appUpdateDismissedVer = nextVer; renderAppUpdateBanner(); };
    }

    async function checkAppUpdate(silent = false) {
      const inv = ctx.getTauriInvoke();
      if (!inv || appUpdateBusy || appUpdateInstalling) {
        if (!silent) renderAppUpdaterCard();
        return;
      }
      appUpdateBusy = true;
      appUpdateLastCheckedMs = Date.now();
      if (!silent) appUpdateError = "";
      renderAppUpdaterCard();
      try {
        const res = await inv("check_app_update");
        appUpdateCheckedAt = new Date().toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
        if (res && res.ok) {
          appUpdateInfo = res;
          appUpdateError = "";
          if (res.available && res.version) {
            const isFirstNotice = appUpdateNotifiedVer !== String(res.version);
            if (isFirstNotice) {
              appUpdateNotifiedVer = String(res.version);
              if (appUpdateDismissedVer && appUpdateDismissedVer !== String(res.version)) {
                appUpdateDismissedVer = "";
              }
              ctx.showToast(`Omen v${res.version} is ready — click Update & Restart in the top bar!`);
            } else if (!silent) {
              appUpdateDismissedVer = "";
              ctx.showToast(`Omen v${res.version} is ready to install!`);
            }
          } else if (!res.available && !silent) {
            ctx.showToast(`Omen v${res.currentVersion || (ctx.liveStatusInfo && ctx.liveStatusInfo.version) || "—"} is up to date.`);
          }
        } else {
          appUpdateInfo = res || { ok: false, available: false, currentVersion: (ctx.liveStatusInfo && ctx.liveStatusInfo.version) || "—" };
          const rawErr = String((res && res.error) || "Update manifest unavailable");
          appUpdateError = silent ? "" : rawErr;
        }
      } catch (e) {
        if (!silent) appUpdateError = String(e || "Update check failed");
      } finally {
        appUpdateBusy = false;
        renderAppUpdaterCard();
        syncToolsUpdateDot();
      }
    }

    async function installAppUpdate() {
      const inv = ctx.getTauriInvoke();
      if (!inv || appUpdateInstalling) return;
      appUpdateInstalling = true;
      appUpdateError = "";
      appUpdateProgress = {
        phase: "downloading",
        version: (appUpdateInfo && appUpdateInfo.version) || "",
        downloaded: 0,
        total: null,
        pct: 5
      };
      renderAppUpdaterCard();
      renderAppUpdateBanner();
      try {
        const res = await inv("install_app_update");
        if (res && res.installed) {
          appUpdateProgress = { phase: "restarting", version: res.version, pct: 100 };
          renderAppUpdaterCard();
          renderAppUpdateBanner();
          ctx.showToast(`Installing Omen v${res.version} — restarting…`);
        } else {
          ctx.showToast((res && res.message) || "Omen is already up to date.");
          appUpdateInstalling = false;
          appUpdateProgress = null;
          renderAppUpdaterCard();
          renderAppUpdateBanner();
        }
      } catch (e) {
        appUpdateInstalling = false;
        appUpdateProgress = null;
        appUpdateError = String(e || "Auto-update install failed — use Download Installer link.");
        ctx.showToast("App update failed — click Download Installer or check Tools.");
        renderAppUpdaterCard();
        renderAppUpdateBanner();
      }
    }

    function renderAppUpdaterCard() {
      const card = document.getElementById("appUpdaterCard");
      if (!card) return;
      const inv = ctx.getTauriInvoke();
      const curVer = (appUpdateInfo && appUpdateInfo.currentVersion) || (ctx.liveStatusInfo && ctx.liveStatusInfo.version) || "—";
      const hasUpdate = Boolean(appUpdateInfo && appUpdateInfo.available && appUpdateInfo.version);
      const isBusy = appUpdateBusy || appUpdateInstalling;

      if (!inv) {
        card.innerHTML = `
          <div class="card-hdr">
            <div class="hdr-left">
              <span class="card-title">Omen Desktop App Updates</span>
              <span class="pill pill-amber pill-xs num">v${ctx.escHtml(curVer)}</span>
            </div>
            <span class="dim" style="font-size:11px;">Browser Preview Mode</span>
          </div>
          <div class="subbox" style="margin-bottom:10px;font-size:12px;">
            1-click Ed25519-signed auto-updates run inside the native Windows <b>Omen</b> app.
          </div>
          <div class="updater-actions-row">
            <button id="appOpenReleasesBtn" class="btn btn-sm btn-ghost" type="button">Open GitHub Releases</button>
          </div>
        `;
        const relBtn = document.getElementById("appOpenReleasesBtn");
        if (relBtn) relBtn.onclick = () => ctx.openExternalUrl(OMEN_RELEASES_URL);
        return;
      }

      let statusHtml = "";
      if (appUpdateInstalling) {
        statusHtml = `<div class="subbox" style="margin-bottom:10px;border-color:var(--border-brass);color:var(--gold-bright);">${ctx.ico("clock")} ${ctx.escHtml(formatUpdateProgressText())}</div>`;
      } else if (appUpdateBusy) {
        statusHtml = `<div class="subbox" style="margin-bottom:10px;border-color:var(--border-brass);color:var(--gold-bright);">${ctx.ico("clock")} Checking GitHub Releases for signed updates…</div>`;
      } else if (hasUpdate) {
        const notes = String(appUpdateInfo.body || "").trim().slice(0, 260);
        const errCallout = appUpdateError
          ? `<div class="subbox" style="margin-bottom:10px;border-color:var(--crimson,#c24b4b);background:rgba(194,75,75,0.10);color:var(--crimson-bright,#f87171);font-size:11.5px;">${ctx.ico("warn")} ${ctx.escHtml(appUpdateError)}</div>`
          : "";
        statusHtml = `<div class="updater-remote-box has-update">
          <div style="display:flex;justify-content:space-between;align-items:center;gap:8px;flex-wrap:wrap;">
            <span><b>New Release Ready:</b> <code>v${ctx.escHtml(appUpdateInfo.version)}</code>${appUpdateInfo.date ? ` · ${ctx.escHtml(String(appUpdateInfo.date).slice(0, 10))}` : ""}</span>
            <span class="pill pill-amber pill-xs">Ed25519 Verified</span>
          </div>
          ${notes ? `<div class="dim" style="font-size:11px;margin-top:6px;white-space:pre-line;">${ctx.escHtml(notes)}</div>` : ""}
        </div>${errCallout}`;
      } else if (appUpdateError) {
        statusHtml = `<div class="subbox" style="margin-bottom:10px;border-color:var(--crimson,#c24b4b);background:rgba(194,75,75,0.10);color:var(--crimson-bright,#f87171);font-size:11.5px;">${ctx.ico("warn")} ${ctx.escHtml(appUpdateError)}</div>`;
      } else if (appUpdateInfo && appUpdateInfo.ok) {
        statusHtml = `<div class="subbox" style="margin-bottom:10px;border-color:var(--sage);color:var(--sage-bright);">${ctx.ico("check")} Omen v${ctx.escHtml(curVer)} is up to date${appUpdateCheckedAt ? ` (checked ${ctx.escHtml(appUpdateCheckedAt)})` : ""}.</div>`;
      }

      card.innerHTML = `
        <div class="card-hdr">
          <div class="hdr-left">
            <span class="card-title">Omen Desktop App Updates</span>
            <span class="pill ${hasUpdate ? "pill-amber" : "pill-green"} pill-xs num">v${ctx.escHtml(curVer)}</span>
          </div>
          <span class="dim" style="font-size:11px;">Ed25519 Signed · GitHub Releases</span>
        </div>
        ${statusHtml}
        <div class="updater-actions-row">
          <button id="appCheckUpdateBtn" class="btn btn-sm" type="button" ${isBusy ? "disabled" : ""}>Check App Updates</button>
          ${hasUpdate ? `<button id="appInstallUpdateBtn" class="btn btn-sm btn-brass" type="button" ${isBusy ? "disabled" : ""}>${appUpdateError ? "Retry Update" : "Download &amp; Restart"} (v${ctx.escHtml(appUpdateInfo.version)})</button>` : ""}
          <button id="appOpenReleasesBtn" class="btn btn-sm btn-ghost" type="button">GitHub Releases</button>
        </div>
      `;

      const chkBtn = document.getElementById("appCheckUpdateBtn");
      if (chkBtn) chkBtn.onclick = () => checkAppUpdate(false);
      const instBtn = document.getElementById("appInstallUpdateBtn");
      if (instBtn) instBtn.onclick = () => installAppUpdate();
      const relBtn = document.getElementById("appOpenReleasesBtn");
      if (relBtn) relBtn.onclick = () => ctx.openExternalUrl(OMEN_RELEASES_URL);
    }

    return {
      fetchPobUpdateStatus,
      triggerPobRuntimeUpdate,
      triggerPobRuntimeRollback,
      renderPobUpdaterCard,
      syncToolsUpdateDot,
      formatUpdateProgressText,
      renderAppUpdateBanner,
      checkAppUpdate,
      installAppUpdate,
      renderAppUpdaterCard,
      getPobUpdateStatus: () => pobUpdateStatus,
      getAppUpdateLastCheckedMs: () => appUpdateLastCheckedMs,
      setAppUpdateProgress: (p) => { appUpdateProgress = p; }
    };
  };
})();
