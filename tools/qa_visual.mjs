#!/usr/bin/env node
// Omen Dual-Viewport Chrome/Edge CDP Visual QA Harness
// Zero npm dependencies (Node built-ins + raw CDP WebSocket).
//
// Usage:
//   node tools/qa_visual.mjs [--url http://127.0.0.1:8765] [--out-dir <dir>] [--capture-docs]
//
// Verifies ALL primary views at BOTH 1380x880 (desktop) AND 820x900 (Windows half-screen Snap),
// plus popup.html at 420x620 with a real PoE 2 1.0 Ctrl+Alt+C item:
//   - Zero horizontal overflow (scrollWidth <= innerWidth + 1) with exact element diagnostics
//   - Zero broken visible images (naturalWidth === 0)
//   - Zero pageErrors and zero console.error messages
//   - Optional --capture-docs flag saves clean 1380x880 JPEG (q=90) screenshots to docs/assets/

import { spawn } from "node:child_process";
import fs from "node:fs";
import http from "node:http";
import net from "node:net";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(__dirname, "..");
const UI_DIR = path.join(REPO_ROOT, "ui");
const DOCS_ASSETS_DIR = path.join(REPO_ROOT, "docs", "assets");

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

const MIME = {
  ".html": "text/html; charset=utf-8",
  ".js": "application/javascript; charset=utf-8",
  ".mjs": "application/javascript; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".json": "application/json; charset=utf-8",
  ".png": "image/png",
  ".jpg": "image/jpeg",
  ".jpeg": "image/jpeg",
  ".webp": "image/webp",
  ".svg": "image/svg+xml",
  ".ico": "image/x-icon",
};

const AGONY_CORE = `Item Class: Crossbows
Rarity: Rare
Agony Core
Esoteric Crossbow
--------
Physical Damage: 79-236 (augmented)
Fire Damage: 41-70 (fire)
Critical Hit Chance: 6.35% (augmented)
Attacks per Second: 1.45
Reload Time: 0.95
--------
Requires: Level 61, 55 (augmented) Str, 55 (augmented) Dex
--------
Item Level: 71
--------
{ Implicit Modifier }
16(15-20)% chance to double Projectiles of Merging Skills
--------
{ Prefix Modifier "Mercenary's" (Tier: 5) — Damage, Physical, Attack }
43(35-44)% increased Physical Damage
+88(73-97) to Accuracy Rating
{ Prefix Modifier "Scorching" (Tier: 5) — Damage, Elemental, Fire, Attack }
Adds 41(36-49) to 70(54-74) Fire Damage
{ Prefix Modifier "Bloodthirsty" (Tier: 4) — Damage, Physical, Attack }
128(110-134)% increased Physical Damage
{ Suffix Modifier "of the Sharpshooter" (Tier: 3) }
+3 to Level of all Projectile Skills
{ Suffix Modifier "of Disaster" (Tier: 4) — Attack, Critical }
27(27-36)% increased Critical Hit Chance`;

function parseArgs(argv) {
  const opts = {
    url: (process.env.OMEN_URL || "http://127.0.0.1:8765").replace(/\/+$/, ""),
    outDir: process.env.OUT_DIR || path.join(os.tmpdir(), "omen-qa-out"),
    captureDocs: false,
  };
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === "--url" && argv[i + 1]) {
      opts.url = argv[++i].replace(/\/+$/, "");
    } else if (a.startsWith("--url=")) {
      opts.url = a.slice(6).replace(/\/+$/, "");
    } else if (a === "--out-dir" && argv[i + 1]) {
      opts.outDir = argv[++i];
    } else if (a.startsWith("--out-dir=")) {
      opts.outDir = a.slice(10);
    } else if (a === "--capture-docs") {
      opts.captureDocs = true;
    } else if (a === "--help" || a === "-h") {
      console.log(
        "Usage: node tools/qa_visual.mjs [--url http://127.0.0.1:8765] [--out-dir <dir>] [--capture-docs]"
      );
      process.exit(0);
    }
  }
  return opts;
}

function findBrowserExecutable() {
  const localAppData = process.env.LOCALAPPDATA || "";
  const candidates = [
    process.env.OMEN_CHROME_PATH,
    "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe",
    "C:\\Program Files (x86)\\Google\\Chrome\\Application\\chrome.exe",
    localAppData ? path.join(localAppData, "Google", "Chrome", "Application", "chrome.exe") : "",
    "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe",
    "C:\\Program Files\\Microsoft\\Edge\\Application\\msedge.exe",
    localAppData ? path.join(localAppData, "Microsoft", "Edge", "Application", "msedge.exe") : "",
  ].filter(Boolean);

  for (const p of candidates) {
    if (fs.existsSync(p)) return p;
  }
  throw new Error(
    "No headless Chromium browser found. Set OMEN_CHROME_PATH or install Chrome/Edge."
  );
}

function getFreePort() {
  return new Promise((resolve, reject) => {
    const srv = net.createServer();
    srv.unref();
    srv.on("error", reject);
    srv.listen(0, "127.0.0.1", () => {
      const addr = srv.address();
      const port = typeof addr === "object" && addr ? addr.port : 0;
      srv.close(() => resolve(port));
    });
  });
}

function startUiProxyServer(apiOrigin) {
  const uiRoot = path.resolve(UI_DIR);
  const srv = http.createServer(async (req, res) => {
    const urlPath = (req.url || "/").split("?")[0];
    if (urlPath.startsWith("/api/")) {
      try {
        const chunks = [];
        for await (const c of req) chunks.push(c);
        const body = chunks.length ? Buffer.concat(chunks) : undefined;
        const upstream = await fetch(`${apiOrigin}${req.url}`, {
          method: req.method,
          headers: req.headers["content-type"]
            ? { "content-type": req.headers["content-type"] }
            : {},
          body: req.method === "GET" || req.method === "HEAD" ? undefined : body,
        });
        const buf = Buffer.from(await upstream.arrayBuffer());
        res.writeHead(upstream.status, {
          "content-type": upstream.headers.get("content-type") || "application/octet-stream",
        });
        res.end(buf);
      } catch (e) {
        res.writeHead(502, { "content-type": "application/json" });
        res.end(JSON.stringify({ ok: false, error: String(e) }));
      }
      return;
    }
    const rel = urlPath === "/" ? "index.html" : urlPath.replace(/^\/+/, "");
    const full = path.resolve(uiRoot, rel);
    if (!full.startsWith(uiRoot) || !fs.existsSync(full) || fs.statSync(full).isDirectory()) {
      res.writeHead(404);
      res.end("Not Found");
      return;
    }
    const ext = path.extname(full).toLowerCase();
    res.writeHead(200, { "content-type": MIME[ext] || "application/octet-stream" });
    fs.createReadStream(full).pipe(res);
  });

  return new Promise((resolve, reject) => {
    srv.on("error", reject);
    srv.listen(0, "127.0.0.1", () => {
      const addr = srv.address();
      resolve({ srv, port: typeof addr === "object" && addr ? addr.port : 0 });
    });
  });
}

class CDPClient {
  constructor(wsUrl) {
    this.wsUrl = wsUrl;
    this.nextId = 1;
    this.pending = new Map();
    this.consoleErrors = [];
    this.pageErrors = [];
  }

  async connect() {
    this.ws = new WebSocket(this.wsUrl);
    await new Promise((resolve, reject) => {
      this.ws.addEventListener("open", resolve, { once: true });
      this.ws.addEventListener("error", reject, { once: true });
    });
    this.ws.addEventListener("message", (ev) => {
      const msg = JSON.parse(ev.data.toString());
      if (msg.id && this.pending.has(msg.id)) {
        const { resolve, reject } = this.pending.get(msg.id);
        this.pending.delete(msg.id);
        if (msg.error) reject(new Error(msg.error.message || JSON.stringify(msg.error)));
        else resolve(msg.result);
      } else if (msg.method === "Runtime.exceptionThrown") {
        const txt =
          msg.params?.exceptionDetails?.exception?.description ||
          msg.params?.exceptionDetails?.text ||
          "Uncaught exception";
        this.pageErrors.push(txt);
      } else if (msg.method === "Runtime.consoleAPICalled" && msg.params?.type === "error") {
        const txt = (msg.params.args || [])
          .map((a) => a.value ?? a.description ?? "")
          .join(" ");
        this.consoleErrors.push(txt);
      }
    });
    await this.send("Page.enable");
    await this.send("Runtime.enable");
    await this.send("DOM.enable");
  }

  send(method, params = {}) {
    const id = this.nextId++;
    return new Promise((resolve, reject) => {
      this.pending.set(id, { resolve, reject });
      this.ws.send(JSON.stringify({ id, method, params }));
    });
  }

  async eval(expr) {
    const res = await this.send("Runtime.evaluate", {
      expression: expr,
      awaitPromise: true,
      returnByValue: true,
    });
    if (res?.exceptionDetails) {
      throw new Error(
        res.exceptionDetails.exception?.description ||
          res.exceptionDetails.text ||
          "CDP eval failed"
      );
    }
    return res?.result?.value;
  }

  async setViewport(width, height) {
    await this.send("Emulation.setDeviceMetricsOverride", {
      width,
      height,
      deviceScaleFactor: 1,
      mobile: false,
    });
    await sleep(320);
  }

  async capture(destPath, format = "png", quality = 90) {
    const params = format === "jpeg" ? { format: "jpeg", quality } : { format: "png" };
    const { data } = await this.send("Page.captureScreenshot", params);
    fs.mkdirSync(path.dirname(destPath), { recursive: true });
    fs.writeFileSync(destPath, Buffer.from(data, "base64"));
    return destPath;
  }

  close() {
    try {
      this.ws?.close();
    } catch {}
  }
}

async function launchBrowser(browserPath) {
  const cdpPort = await getFreePort();
  const userDataDir = fs.mkdtempSync(path.join(os.tmpdir(), "omen-qa-chrome-"));
  const proc = spawn(
    browserPath,
    [
      "--headless=new",
      `--remote-debugging-port=${cdpPort}`,
      `--user-data-dir=${userDataDir}`,
      "--disable-gpu-sandbox",
      "--no-first-run",
      "--no-default-browser-check",
      "--window-size=1380,880",
      "about:blank",
    ],
    { stdio: "ignore" }
  );

  for (let i = 0; i < 48; i++) {
    try {
      const r = await fetch(`http://127.0.0.1:${cdpPort}/json/list`);
      if (r.ok) {
        const tabs = await r.json();
        const page = tabs.find((t) => t.type === "page" && t.webSocketDebuggerUrl);
        if (page) return { proc, userDataDir, wsUrl: page.webSocketDebuggerUrl };
      }
    } catch {}
    await sleep(250);
  }
  try {
    proc.kill();
  } catch {}
  throw new Error(`Headless browser CDP did not start on port ${cdpPort}`);
}

const AUDIT_DOM_EXPR = `(() => {
  const vw = window.innerWidth;
  const sw = document.documentElement.scrollWidth;
  const overflowPx = sw - vw;
  const offenders = [];
  if (overflowPx > 1) {
    const all = document.querySelectorAll("*");
    for (let i = 0; i < all.length; i++) {
      const el = all[i];
      const st = getComputedStyle(el);
      if (st.display === "none" || st.visibility === "hidden" || Number(st.opacity) === 0) continue;
      const r = el.getBoundingClientRect();
      if (r.width <= 0 || r.height <= 0) continue;
      if (r.right > vw + 1.5) {
        const tag = el.tagName.toLowerCase();
        const id = el.id ? "#" + el.id : "";
        const cls = typeof el.className === "string" && el.className.trim()
          ? "." + el.className.trim().split(/\\s+/).slice(0, 3).join(".")
          : "";
        offenders.push({
          selector: tag + id + cls,
          right: Math.round(r.right),
          width: Math.round(r.width),
          overflow: Math.round(r.right - vw),
        });
      }
    }
    offenders.sort((a, b) => b.overflow - a.overflow);
  }

  const brokenImgs = [];
  const imgs = document.querySelectorAll("img");
  for (let i = 0; i < imgs.length; i++) {
    const img = imgs[i];
    const st = getComputedStyle(img);
    if (st.display === "none" || st.visibility === "hidden") continue;
    const r = img.getBoundingClientRect();
    if (r.width === 0 && r.height === 0 && img.offsetParent === null) continue;
    if (img.complete && img.naturalWidth === 0) {
      brokenImgs.push({
        src: img.getAttribute("src") || "",
        alt: img.getAttribute("alt") || "",
      });
    }
  }

  return {
    innerWidth: vw,
    scrollWidth: sw,
    overflowPx,
    offenders: offenders.slice(0, 8),
    brokenImgs,
  };
})()`;

async function main() {
  const opts = parseArgs(process.argv.slice(2));
  fs.mkdirSync(opts.outDir, { recursive: true });

  // Probe live Omen backend cleanly before spawning headless Chromium
  let statusJson = null;
  try {
    const stRes = await fetch(`${opts.url}/api/status`);
    statusJson = await stRes.json();
  } catch (e) {
    console.error(`[FAIL] Cannot reach Omen API at ${opts.url}/api/status: ${e.message}`);
    process.exit(1);
  }
  if (!statusJson || !statusJson.ok) {
    console.error(`[FAIL] Omen API at ${opts.url}/api/status returned non-ok:`, statusJson);
    process.exit(1);
  }

  const browserPath = findBrowserExecutable();
  console.log(`[INFO] Browser: ${browserPath}`);
  console.log(`[INFO] API Origin: ${opts.url} (pobReady=${Boolean(statusJson.pobReady)})`);
  console.log(`[INFO] Out Dir: ${opts.outDir}${opts.captureDocs ? " (+ --capture-docs -> docs/assets/)" : ""}`);

  const { srv, port: staticPort } = await startUiProxyServer(opts.url);
  const { proc, userDataDir, wsUrl } = await launchBrowser(browserPath);
  const cdp = new CDPClient(wsUrl);

  const failures = [];
  const summaryRows = [];

  async function auditAndSnap(viewKey, label, width, height, docsFilename = null) {
    await cdp.setViewport(width, height);
    await cdp.eval(`window.scrollTo(0, 0)`);
    await sleep(160);
    const audit = await cdp.eval(AUDIT_DOM_EXPR);
    const outFile = path.join(opts.outDir, `${viewKey}_${width}x${height}.png`);
    await cdp.capture(outFile, "png");
    if (opts.captureDocs && docsFilename && width === 1380 && height === 880) {
      const docsPath = path.join(DOCS_ASSETS_DIR, docsFilename);
      await cdp.capture(docsPath, "jpeg", 90);
      console.log(`  [DOCS] Saved ${path.relative(REPO_ROOT, docsPath)} (${width}x${height} JPEG q=90)`);
    }

    const overflowOk = audit.scrollWidth <= audit.innerWidth + 1;
    const imgsOk = audit.brokenImgs.length === 0;
    const ok = overflowOk && imgsOk;
    summaryRows.push({ label, viewport: `${width}x${height}`, ok, audit });
    console.log(
      `${ok ? "[PASS]" : "[FAIL]"} ${label} @ ${width}x${height} | scrollW=${audit.scrollWidth}/${audit.innerWidth} | brokenImgs=${audit.brokenImgs.length}`
    );
    if (!overflowOk) {
      const detail = audit.offenders
        .map((o) => `${o.selector} (right=${o.right}, +${o.overflow}px)`)
        .join(", ");
      const msg = `${label} @ ${width}x${height}: horizontal overflow +${audit.overflowPx}px [${detail || "documentElement"}]`;
      failures.push(msg);
      console.error(`  [OVERFLOW] ${msg}`);
    }
    if (!imgsOk) {
      const detail = audit.brokenImgs.map((b) => b.src || b.alt || "(no src)").join(", ");
      const msg = `${label} @ ${width}x${height}: ${audit.brokenImgs.length} broken visible image(s) [${detail}]`;
      failures.push(msg);
      console.error(`  [BROKEN IMG] ${msg}`);
    }
  }

  try {
    await cdp.connect();
    await cdp.send("Page.navigate", { url: `http://127.0.0.1:${staticPort}/index.html` });
    await sleep(3200);

    // Dismiss onboarding wizard if it opened on a fresh profile so views are visible
    await cdp.eval(`(() => {
      const skip = document.querySelector("#onbDismissBtn, #onboardingOverlay [data-onb-skip], #onboardingCloseBtn");
      if (skip) skip.click();
    })()`);
    await sleep(250);

    const DESKTOP = [1380, 880];
    const SNAP = [820, 900];

    // 1. Overview
    await cdp.eval(`document.querySelector('.tab-btn[data-tab="overview"]')?.click()`);
    await sleep(900);
    await auditAndSnap("01_overview", "Overview", DESKTOP[0], DESKTOP[1], "screen-overview.jpg");
    await auditAndSnap("01_overview", "Overview", SNAP[0], SNAP[1]);

    // 2. Passive Tree
    await cdp.eval(`document.querySelector('.tab-btn[data-tab="tree"]')?.click()`);
    await sleep(2200);
    await auditAndSnap("02_tree", "Passive Tree", DESKTOP[0], DESKTOP[1], "screen-passive-tree.jpg");
    await auditAndSnap("02_tree", "Passive Tree", SNAP[0], SNAP[1]);

    // 2b. Endgame Atlas Trees (Tab 2 -> Atlas Tree: Core Atlas -> Take Next -> Atlas Masters)
    await cdp.setViewport(DESKTOP[0], DESKTOP[1]);
    await cdp.eval(`document.getElementById("viewAtlasBtn")?.click()`);
    await sleep(450);
    await cdp.eval(`document.querySelector('#atlasInspectorPane [data-atlas-sub="core"]')?.click()`);
    await sleep(300);
    await cdp.eval(`document.getElementById("atlasTakeNextBtn")?.click()`);
    await sleep(250);
    const atlasCoreStats = await cdp.eval(`(() => {
      const c = document.getElementById("atlasCanvas");
      const r = c ? c.getBoundingClientRect() : null;
      const pills = document.querySelectorAll("#atlasInspectorPane .atlas-tree-pill").length;
      const phases = document.querySelectorAll("#atlasInspectorPane .atlas-phase-card").length;
      const allocTxt = document.querySelector("#atlasInspectorPane .atlas-prog-top .pill")?.textContent?.trim() || "";
      return {
        canvasVisible: Boolean(c && r && r.width > 200 && r.height > 200),
        canvasBottomPx: r ? Math.round(r.bottom) : 9999,
        viewportH: window.innerHeight,
        pills,
        phases,
        allocTxt
      };
    })()`);
    if (
      !atlasCoreStats ||
      !atlasCoreStats.canvasVisible ||
      atlasCoreStats.pills !== 8 ||
      atlasCoreStats.phases < 5 ||
      atlasCoreStats.canvasBottomPx > atlasCoreStats.viewportH + 4
    ) {
      failures.push(`Atlas Tree State 1 (Core Atlas) check failed: ${JSON.stringify(atlasCoreStats)}`);
    }
    await auditAndSnap("02b_atlas_core", "Atlas Tree (Core Atlas)", DESKTOP[0], DESKTOP[1]);
    await auditAndSnap("02b_atlas_core", "Atlas Tree (Core Atlas)", SNAP[0], SNAP[1]);

    // 2c. Atlas Masters 3-column Board
    await cdp.setViewport(DESKTOP[0], DESKTOP[1]);
    await cdp.eval(`document.querySelector('#atlasInspectorPane [data-atlas-sub="masters"]')?.click()`);
    await sleep(350);
    const atlasMastersStats = await cdp.eval(`(() => ({
      cols: document.querySelectorAll("#atlasMastersBoard .atlas-master-col").length,
      nodes: document.querySelectorAll("#atlasMastersBoard .atlas-master-node").length
    }))()`);
    if (!atlasMastersStats || atlasMastersStats.cols !== 3 || atlasMastersStats.nodes !== 36) {
      failures.push(`Atlas Tree State 2 (Atlas Masters) check failed: ${JSON.stringify(atlasMastersStats)}`);
    }
    await auditAndSnap("02c_atlas_masters", "Atlas Tree (Atlas Masters)", DESKTOP[0], DESKTOP[1]);
    await auditAndSnap("02c_atlas_masters", "Atlas Tree (Atlas Masters)", SNAP[0], SNAP[1]);

    // Cleanly reset temporary QA click and return to Passive Tree
    await cdp.eval(`(() => {
      try { localStorage.removeItem("omen_atlas_trees_v1"); } catch (_) {}
      document.getElementById("viewMainBtn")?.click();
    })()`);
    await sleep(200);

    // 3. Skills & Gems
    await cdp.eval(`document.querySelector('.tab-btn[data-tab="skills"]')?.click()`);
    await sleep(1200);
    await auditAndSnap("03_skills", "Skills & Gems", DESKTOP[0], DESKTOP[1], "screen-skills.jpg");
    await auditAndSnap("03_skills", "Skills & Gems", SNAP[0], SNAP[1]);

    // 4. Gear & Trade -> Compare on Agony Core
    await cdp.eval(`document.querySelector('.tab-btn[data-tab="gear"]')?.click()`);
    await sleep(900);
    await cdp.eval(`(() => {
      const ta = document.getElementById("manualItemPaste");
      if (ta) ta.value = ${JSON.stringify(AGONY_CORE)};
      document.getElementById("evalManualBtn")?.click();
    })()`);
    await sleep(1800);
    await cdp.eval(`document.querySelector('#inspTabBar [data-insp-tab="compare"]')?.click()`);
    await sleep(450);
    await auditAndSnap("04_gear_compare", "Gear & Trade (Compare)", DESKTOP[0], DESKTOP[1]);
    await auditAndSnap("04_gear_compare", "Gear & Trade (Compare)", SNAP[0], SNAP[1]);

    // 5. Gear & Trade -> Craft Lab on Agony Core
    await cdp.eval(`document.querySelector('#inspTabBar [data-insp-tab="craft"]')?.click()`);
    await sleep(1800);
    await auditAndSnap("05_gear_craft", "Gear & Trade (Craft Lab)", DESKTOP[0], DESKTOP[1], "screen-gear.jpg");
    await auditAndSnap("05_gear_craft", "Gear & Trade (Craft Lab)", SNAP[0], SNAP[1]);

    // 5b. Craft Studio (Tab 5 — Empirical PoE 2 1.0.1.1 Workbench + Goal Calculator)
    await cdp.setViewport(DESKTOP[0], DESKTOP[1]);
    await cdp.eval(`document.querySelector('.tab-btn[data-tab="craft"]')?.click()`);
    for (let i = 0; i < 40; i++) {
      const ready = await cdp.eval(`Boolean(document.getElementById("csApplyArmedBtn") && document.querySelectorAll("#csBaseSel option").length > 10)`);
      if (ready) break;
      await sleep(150);
    }
    if (opts.captureDocs) {
      // Seed a crisp rare craft + live Goal Calculator odds for the docs screenshot
      await cdp.eval(`(() => {
        const alc = document.querySelector('#craftStudioRoot [data-cs-action="alchemy"]');
        if (alc) alc.click();
      })()`);
      await sleep(200);
      await cdp.eval(`document.getElementById("csApplyArmedBtn")?.click()`);
      await sleep(700);
      await cdp.eval(`(() => {
        const ex = document.querySelector('#craftStudioRoot [data-cs-action="exalt"]');
        if (ex) ex.click();
      })()`);
      await sleep(200);
      await cdp.eval(`document.getElementById("csAutoTargetBtn")?.click()`);
      await sleep(600);
      await cdp.eval(`document.getElementById("csRunCalcBtn")?.click()`);
      await sleep(1000);
      await cdp.eval(`document.querySelectorAll(".toast, #toastContainer > *").forEach((el) => el.remove())`);
      await sleep(150);
    }
    await auditAndSnap("05b_craft_studio", "Craft Studio (Tab 5)", DESKTOP[0], DESKTOP[1], "screen-craft-studio.jpg");
    await auditAndSnap("05b_craft_studio", "Craft Studio (Tab 5)", SNAP[0], SNAP[1]);

    // Optional docs capture: Smart Item Shopper (non-mutating, zero auto Trade 2 queries)
    if (opts.captureDocs) {
      await cdp.setViewport(DESKTOP[0], DESKTOP[1]);
      await cdp.eval(`document.querySelector('.tab-btn[data-tab="gear"]')?.click()`);
      await sleep(450);
      await cdp.eval(`(() => {
        const btn = document.querySelector('#upgradeAdvisorCard [data-adv-view="market"]');
        if (btn) btn.click();
        const card = document.getElementById("upgradeAdvisorCard");
        if (card) card.scrollIntoView({ behavior: "instant", block: "start" });
      })()`);
      await sleep(700);
      const shopperPath = path.join(DOCS_ASSETS_DIR, "screen-shopper.jpg");
      await cdp.capture(shopperPath, "jpeg", 90);
      console.log(`  [DOCS] Saved ${path.relative(REPO_ROOT, shopperPath)} (1380x880 JPEG q=90)`);
    }

    // 6. Tools Drawer -> Waystone Batch Scanner
    await cdp.eval(`document.getElementById("toolsDrawerBtn")?.click()`);
    await sleep(600);
    await cdp.eval(`(() => {
      document.querySelector('#toolsDrawerTabs [data-tools-tab="utilities"]')?.click();
      document.querySelector('[data-wsmode="batch"]')?.click();
      const box = document.getElementById("waystoneRegexBuilderCard");
      if (box) box.scrollIntoView({ behavior: "instant", block: "start" });
    })()`);
    await sleep(550);
    await auditAndSnap(
      "06_tools_waystone_batch",
      "Tools Drawer (Waystone Batch)",
      DESKTOP[0],
      DESKTOP[1],
      "screen-waystones.jpg"
    );
    await auditAndSnap("06_tools_waystone_batch", "Tools Drawer (Waystone Batch)", SNAP[0], SNAP[1]);

    // 6b. Main Tab -> Vaal Temple Solver (3-State State-Machine QA: Loaded Turn -> Xipocado's Console -> In-Temple Run)
    await cdp.setViewport(DESKTOP[0], DESKTOP[1]);
    await cdp.eval(`document.getElementById("closeToolsDrawerBtn")?.click()`);
    await sleep(150);
    await cdp.eval(`document.querySelector('.tab-btn[data-tab="temple"]')?.click()`);
    for (let i = 0; i < 40; i++) {
      const ready = await cdp.eval(`Boolean(document.getElementById("templeDemoBtn"))`);
      if (ready) break;
      await sleep(150);
    }
    await cdp.eval(`document.getElementById("templeDemoBtn")?.click()`);
    await sleep(250);
    for (let i = 0; i < 40; i++) {
      const stats = await cdp.eval(`({
        cells: document.querySelectorAll("#templeBoardGrid .temple-cell").length,
        steps: document.querySelectorAll("#templeSolverRoot .temple-step-card").length,
        hasMulti: [...document.querySelectorAll("#templeBoardGrid .temple-step-badge")].some((el) => el.textContent.includes("+"))
      })`);
      if (stats && stats.cells === 81 && stats.steps >= 3 && stats.hasMulti) break;
      await sleep(150);
    }
    const templeStats = await cdp.eval(`(() => {
      const grid = document.getElementById("templeBoardGrid");
      const rect = grid ? grid.getBoundingClientRect() : null;
      const badges = [...document.querySelectorAll("#templeBoardGrid .temple-step-badge")].map((el) => el.textContent.trim());
      const e1Cell = document.querySelector('#templeBoardGrid .temple-cell[data-temple-cell="4"]');
      return {
        cells: document.querySelectorAll("#templeBoardGrid .temple-cell").length,
        steps: document.querySelectorAll("#templeSolverRoot .temple-step-card").length,
        handPills: document.querySelectorAll("#templeSolverRoot .temple-hand-strip .temple-hand-pill").length,
        hasMultiStepBadge: badges.some((b) => b.includes("+")),
        isDiamond: Boolean(grid && grid.classList.contains("is-diamond")),
        hasDetachedAtziri: Boolean(document.querySelector("#templeBoardGrid .temple-detached-node.is-atziri")),
        hasDetachedEntrance: Boolean(document.querySelector("#templeBoardGrid .temple-detached-node.is-entrance")),
        e1HasNoAtziriImg: Boolean(e1Cell && !e1Cell.querySelector("img")),
        boardBottomPx: rect ? Math.round(rect.bottom) : 9999,
        viewportH: window.innerHeight
      };
    })()`);
    if (
      !templeStats ||
      templeStats.cells !== 81 ||
      templeStats.steps < 1 ||
      templeStats.handPills < 6 ||
      !templeStats.hasMultiStepBadge ||
      !templeStats.isDiamond ||
      !templeStats.hasDetachedAtziri ||
      !templeStats.hasDetachedEntrance ||
      !templeStats.e1HasNoAtziriImg ||
      templeStats.boardBottomPx > templeStats.viewportH + 4
    ) {
      failures.push(`Vaal Temple State 1 (Loaded Turn) check failed: ${JSON.stringify(templeStats)}`);
    }
    if (opts.captureDocs) {
      await cdp.eval(`document.querySelectorAll(".toast, #toastContainer > *").forEach((el) => el.remove())`);
    }
    await sleep(250);
    await auditAndSnap("06b_tools_vaal_temple", "Main Tab (Vaal Temple)", DESKTOP[0], DESKTOP[1], "screen-temple.jpg");
    await auditAndSnap("06b_tools_vaal_temple", "Main Tab (Vaal Temple)", SNAP[0], SNAP[1]);

    // State 2: Xipocado's Console modal — assert filtered pool (0 biomes at <36 pts) & no duplicate Phase 1 card
    await cdp.setViewport(DESKTOP[0], DESKTOP[1]);
    await cdp.eval(`document.getElementById("templeArchDefeatedBtn")?.click()`);
    await sleep(300);
    const encAudit = await cdp.eval(`({
      hasEncounter: Boolean(document.querySelector("#templeSolverRoot .temple-encounter-card")),
      hasPhase1DoneBtn: Boolean(document.getElementById("templeDoneInGameBtn")),
      biomeBtns: [...document.querySelectorAll("#templeSolverRoot .temple-enc-add-card")].filter((b) => /Terraforming/i.test(b.textContent || "")).length
    })`);
    if (!encAudit || !encAudit.hasEncounter || encAudit.hasPhase1DoneBtn || encAudit.biomeBtns !== 0) {
      failures.push(`Vaal Temple State 2 (Xipocado Console) check failed: ${JSON.stringify(encAudit)}`);
    }

    // State 3: In-Temple Run Sheet — assert Architect branch + Post-Close Paste CTA & no duplicate Phase 1 card
    await cdp.eval(`document.getElementById("templeCancelEncounterBtn")?.click()`);
    await sleep(200);
    await cdp.eval(`document.getElementById("templeDoneInGameBtn")?.click()`);
    await sleep(300);
    const runAudit = await cdp.eval(`({
      hasRunArchBtn: Boolean(document.getElementById("templeRunKilledArchBtn")),
      hasPostCloseBtn: Boolean(document.getElementById("templePostClosePasteBtn")),
      hasPhase1DoneBtn: Boolean(document.getElementById("templeDoneInGameBtn")),
      archBtnCount: [...document.querySelectorAll("#templeSolverRoot button")].filter((b) => /Architect Defeated/i.test(b.textContent || "")).length
    })`);
    if (!runAudit || !runAudit.hasRunArchBtn || !runAudit.hasPostCloseBtn || runAudit.hasPhase1DoneBtn || runAudit.archBtnCount !== 1) {
      failures.push(`Vaal Temple State 3 (In-Temple Run) check failed: ${JSON.stringify(runAudit)}`);
    }

    // 6c. Tools Drawer -> Stash & Reward Lens (3-State State-Machine QA: Empty Ready -> Annotated Scan -> Exchange & Mechanics)
    await cdp.setViewport(DESKTOP[0], DESKTOP[1]);
    await cdp.eval(`document.getElementById("toolsDrawerBtn")?.click()`);
    await sleep(150);
    await cdp.eval(`document.querySelector('#toolsDrawerTabs [data-tools-tab="lens"]')?.click()`);
    for (let i = 0; i < 40; i++) {
      const ready = await cdp.eval(`Boolean(document.getElementById("lensDemoBtn") || document.getElementById("lensDropDemoBtn"))`);
      if (ready) break;
      await sleep(150);
    }
    const lensState1 = await cdp.eval(`(() => {
      const dz = document.getElementById("lensDropzone");
      const r = dz ? dz.getBoundingClientRect() : null;
      return {
        hasDropzone: Boolean(dz),
        hasGuideCards: document.querySelectorAll("#lensRoot .lens-guide-card").length,
        dropBottomPx: r ? Math.round(r.bottom) : 9999,
        viewportH: window.innerHeight
      };
    })()`);
    if (!lensState1 || !lensState1.hasDropzone || lensState1.hasGuideCards < 3 || lensState1.dropBottomPx > lensState1.viewportH + 4) {
      failures.push(`Stash Lens State 1 (Ready Dropzone) check failed: ${JSON.stringify(lensState1)}`);
    }
    await auditAndSnap("06c_tools_stash_lens_empty", "Tools Drawer (Stash Lens Ready)", DESKTOP[0], DESKTOP[1]);

    // State 2: Click Load Demo -> Annotated Screenshot Stage + Price Pills + Inspector + Above-the-Fold Check
    await cdp.eval(`(document.getElementById("lensDemoBtn") || document.getElementById("lensDropDemoBtn"))?.click()`);
    for (let i = 0; i < 30; i++) {
      const ok = await cdp.eval(`Boolean(document.getElementById("lensStageImg") && document.querySelectorAll("#lensOverlayLayer .lens-slot-box").length >= 5)`);
      if (ok) break;
      await sleep(120);
    }
    const lensState2 = await cdp.eval(`(() => {
      const img = document.getElementById("lensStageImg");
      const r = img ? img.getBoundingClientRect() : null;
      const pills = document.querySelectorAll("#lensOverlayLayer .lens-slot-box");
      const bestChip = document.querySelector("#lensRoot .lens-best-chip");
      const insp = document.querySelector("#lensInspectorWrap .lens-inspector-card");
      return {
        hasImg: Boolean(img && img.complete && img.naturalWidth > 0),
        pillCount: pills.length,
        hasBestChip: Boolean(bestChip),
        hasInspector: Boolean(insp),
        stageBottomPx: r ? Math.round(r.bottom) : 9999,
        viewportH: window.innerHeight
      };
    })()`);
    if (
      !lensState2 ||
      !lensState2.hasImg ||
      lensState2.pillCount < 5 ||
      !lensState2.hasBestChip ||
      !lensState2.hasInspector ||
      lensState2.stageBottomPx > lensState2.viewportH + 8
    ) {
      failures.push(`Stash Lens State 2 (Annotated Scan) check failed: ${JSON.stringify(lensState2)}`);
    }
    // Click second slot pill and confirm Inspector selection reacts cleanly
    await cdp.eval(`document.querySelectorAll("#lensOverlayLayer .lens-slot-box")[1]?.click()`);
    await sleep(150);
    await auditAndSnap("06c_tools_stash_lens_scan", "Tools Drawer (Stash Lens Scan)", DESKTOP[0], DESKTOP[1]);
    await auditAndSnap("06c_tools_stash_lens_scan", "Tools Drawer (Stash Lens Scan)", SNAP[0], SNAP[1]);

    // State 3: Switch to Exchange & Mechanics Cheat-Sheets sub-view
    await cdp.setViewport(DESKTOP[0], DESKTOP[1]);
    await cdp.eval(`document.querySelector('#lensRoot [data-lens-subview="cheatsheet"]')?.click()`);
    for (let i = 0; i < 40; i++) {
      const ready = await cdp.eval(`Boolean(document.getElementById("lensConvAmount") && document.querySelectorAll("#lensRoot .lens-mech-tab").length >= 12 && document.querySelectorAll("#lensMechListWrap .lens-mech-row").length >= 5)`);
      if (ready) break;
      await sleep(150);
    }
    await sleep(250);
    const lensState3 = await cdp.eval(`(() => {
      const conv = document.getElementById("lensConvAmount");
      const tabs = document.querySelectorAll("#lensRoot .lens-mech-tab").length;
      const rows = document.querySelectorAll("#lensMechListWrap .lens-mech-row").length;
      return { hasConverter: Boolean(conv), mechTabs: tabs, mechRows: rows };
    })()`);
    if (!lensState3 || !lensState3.hasConverter || lensState3.mechTabs < 12 || lensState3.mechRows < 5) {
      failures.push(`Stash Lens State 3 (Exchange & Mechanics) check failed: ${JSON.stringify(lensState3)}`);
    }
    await auditAndSnap("06c_tools_stash_lens_exchange", "Tools Drawer (Exchange & Mechanics)", DESKTOP[0], DESKTOP[1]);
    await auditAndSnap("06c_tools_stash_lens_exchange", "Tools Drawer (Exchange & Mechanics)", SNAP[0], SNAP[1]);

    await cdp.eval(`document.getElementById("closeToolsDrawerBtn")?.click()`);
    await sleep(250);

    // 7. Ctrl+D Popup at 420x620 on Agony Core
    await cdp.send("Page.navigate", { url: `http://127.0.0.1:${staticPort}/popup.html` });
    await cdp.setViewport(420, 620);
    for (let i = 0; i < 40; i++) {
      const ready = await cdp.eval(`typeof window.__omenEvaluateRaw === "function"`);
      if (ready) break;
      await sleep(150);
    }
    await cdp.eval(`window.__omenEvaluateRaw(${JSON.stringify(AGONY_CORE)})`);
    await sleep(1600);
    await auditAndSnap("07_popup_agony_core", "Ctrl+D Popup (Agony Core)", 420, 620);

    // Runtime & Console Errors Assertion
    if (cdp.pageErrors.length > 0) {
      failures.push(`Uncaught pageErrors (${cdp.pageErrors.length}): ${cdp.pageErrors.join(" | ")}`);
      console.error("[FAIL] Page errors:", cdp.pageErrors);
    }
    if (cdp.consoleErrors.length > 0) {
      failures.push(`console.error (${cdp.consoleErrors.length}): ${cdp.consoleErrors.join(" | ")}`);
      console.error("[FAIL] Console errors:", cdp.consoleErrors);
    }

    const passedViews = summaryRows.filter((r) => r.ok).length;
    console.log(
      `\n${failures.length === 0 ? "[PASS]" : "[FAIL]"} Visual QA Summary: ${passedViews}/${summaryRows.length} viewport checks passed | pageErrors=${cdp.pageErrors.length} | consoleErrors=${cdp.consoleErrors.length}`
    );
    if (failures.length > 0) {
      for (const f of failures) console.error(`  [FAIL-DETAIL] ${f}`);
      process.exitCode = 1;
    }
  } finally {
    cdp.close();
    try {
      proc.kill();
    } catch {}
    srv.close();
    try {
      fs.rmSync(userDataDir, { recursive: true, force: true });
    } catch {}
  }
}

main().catch((e) => {
  console.error("[FAIL] qa_visual fatal:", e && e.stack ? e.stack : e);
  process.exit(1);
});
