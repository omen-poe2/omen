/* ==========================================================================
   Omen — Endgame Atlas Passive Trees & Atlas Masters Interactive View (1.0.1)
   Lives inside Tab 2 (Passive Tree | Ascendancy | Atlas Tree)
   ========================================================================== */
(() => {
  "use strict";
  window.OmenModules = window.OmenModules || {};

  const STORAGE_KEY = "omen_atlas_trees_v1";

  window.OmenModules.createAtlasTreesView = function createAtlasTreesView(omen) {
    const data = window.OmenModules.atlasTreesData;
    if (!data || !Array.isArray(data.trees)) {
      return {
        isActive: () => false,
        setActive: () => {},
        selectSubTree: () => {},
        fitView: () => {},
        focusNext: () => {},
        zoomBy: () => {},
        resize: () => {},
        draw: () => {},
        search: () => [],
        flyToSearchHit: () => {},
        getActiveSubTreeId: () => "core"
      };
    }

    // Build fast lookups & undirected adjacency per tree
    const adjByTree = {};
    const nodeMapByTree = {};
    for (const t of data.trees) {
      const nmap = {};
      const adj = {};
      for (const n of t.nodes) {
        nmap[n.id] = n;
        adj[n.id] = [];
      }
      for (const [a, b] of t.edges) {
        if (adj[a]) adj[a].push(b);
        if (adj[b]) adj[b].push(a);
      }
      nodeMapByTree[t.id] = nmap;
      adjByTree[t.id] = adj;
    }

    // Persistent state (shared across all builds!)
    const defaultState = {
      subTree: "core",
      preset: "early", // "early" | "endgame"
      allocated: {},   // { [treeId]: string[] }
      choices: {},     // { [nodeId]: number }
      activeMaster: "hilda",
      masterPicks: {
        hilda: ["Mighty Prey", "Breeding Season", "Ancient Inscriptions", "Claimed Territories"],
        doryani: ["Stitch the Flesh", "Evolutionary Pressure", "Disengaged Safeties", "Improved Calibration"],
        jado: ["Trove Seekers", "Long Days", "Keen Appraisal", "Untold Histories"]
      }
    };

    function loadState() {
      try {
        const raw = JSON.parse(localStorage.getItem(STORAGE_KEY) || "null");
        if (raw && typeof raw === "object") {
          const merged = {
            ...defaultState,
            ...raw,
            allocated: { ...(raw.allocated || {}) },
            choices: { ...(raw.choices || {}) },
            masterPicks: { ...defaultState.masterPicks, ...(raw.masterPicks || {}) }
          };
          if (merged.subTree !== "masters" && !data.treeById[merged.subTree]) merged.subTree = "core";
          if (merged.preset !== "early" && merged.preset !== "endgame") merged.preset = "early";
          if (!data.masterById[merged.activeMaster]) merged.activeMaster = "hilda";
          return merged;
        }
      } catch (_) {}
      return JSON.parse(JSON.stringify(defaultState));
    }

    const st = loadState();
    function saveState() {
      try {
        localStorage.setItem(STORAGE_KEY, JSON.stringify(st));
      } catch (_) {}
    }

    function getAllocSet(treeId) {
      const arr = Array.isArray(st.allocated[treeId]) ? st.allocated[treeId] : [];
      const nmap = nodeMapByTree[treeId] || {};
      const out = new Set();
      for (const id of arr) {
        const s = String(id);
        if (nmap[s] && nmap[s].kind !== "start") out.add(s);
      }
      return out;
    }

    function setAllocSet(treeId, set) {
      const t = data.treeById[treeId];
      if (!t) return;
      const nmap = nodeMapByTree[treeId] || {};
      st.allocated[treeId] = [...set]
        .filter(id => nmap[id] && nmap[id].kind !== "start")
        .sort((a, b) => (nmap[a].order || 999) - (nmap[b].order || 999));
      saveState();
    }

    function getChoiceIndex(node) {
      if (!node || !Array.isArray(node.variants) || !node.variants.length) return -1;
      const saved = st.choices[node.id];
      if (Number.isInteger(saved) && saved >= 0 && saved < node.variants.length) return saved;
      if (node.recChoice) {
        const idx = st.preset === "endgame" ? node.recChoice.endgame : node.recChoice.early;
        if (Number.isInteger(idx) && idx >= 0 && idx < node.variants.length) return idx;
      }
      return 0;
    }

    function getRecChoiceIndex(node) {
      if (!node || !node.recChoice) return 0;
      return st.preset === "endgame" ? node.recChoice.endgame : node.recChoice.early;
    }

    // Shortest path from start + allocated set to targetId
    function shortestPathTo(treeId, targetId, allocSet) {
      const t = data.treeById[treeId];
      if (!t) return [];
      if (targetId === t.startId || allocSet.has(targetId)) return [];
      const adj = adjByTree[treeId] || {};
      const owned = new Set([t.startId, ...allocSet]);
      const prev = {};
      const q = [];
      for (const id of owned) {
        prev[id] = null;
        q.push(id);
      }
      while (q.length) {
        const cur = q.shift();
        const nbs = (adj[cur] || []).slice().sort((a, b) => {
          const oa = (nodeMapByTree[treeId][a] && nodeMapByTree[treeId][a].order) || 999;
          const ob = (nodeMapByTree[treeId][b] && nodeMapByTree[treeId][b].order) || 999;
          return oa - ob;
        });
        for (const nb of nbs) {
          if (prev[nb] !== undefined) continue;
          prev[nb] = cur;
          if (nb === targetId) {
            const chain = [];
            let p = targetId;
            while (p !== null && !owned.has(p)) {
              chain.push(p);
              p = prev[p];
            }
            return chain.reverse();
          }
          q.push(nb);
        }
      }
      return [];
    }

    // Prune any allocated nodes no longer reachable from startId
    function pruneDisconnected(treeId, allocSet) {
      const t = data.treeById[treeId];
      if (!t) return 0;
      const adj = adjByTree[treeId] || {};
      const reachable = new Set([t.startId]);
      const q = [t.startId];
      while (q.length) {
        const cur = q.shift();
        for (const nb of (adj[cur] || [])) {
          if (allocSet.has(nb) && !reachable.has(nb)) {
            reachable.add(nb);
            q.push(nb);
          }
        }
      }
      let pruned = 0;
      for (const id of [...allocSet]) {
        if (!reachable.has(id)) {
          allocSet.delete(id);
          pruned++;
        }
      }
      return pruned;
    }

    function getNextRecommendedId(treeId) {
      const t = data.treeById[treeId];
      if (!t) return null;
      const alloc = getAllocSet(treeId);
      for (const id of t.recommendedOrder) {
        if (!alloc.has(id)) return id;
      }
      return null;
    }

    function getActivePhase(treeId) {
      const t = data.treeById[treeId];
      if (!t || !t.phases.length) return null;
      const alloc = getAllocSet(treeId);
      for (const ph of t.phases) {
        for (let i = ph.start - 1; i < ph.end; i++) {
          const id = t.recommendedOrder[i];
          if (id && !alloc.has(id)) return ph;
        }
      }
      return t.phases[t.phases.length - 1];
    }

    // Runtime canvas & camera state
    let active = false;
    let eventsBound = false;
    let canvas = null;
    let ctx = null;
    let wrapEl = null;
    let mastersBoardEl = null;
    let inspectorEl = null;
    let selectEl = null;
    let animRaf = 0;
    let animTime = 0;
    let lastFrameTs = 0;

    const cam = {
      x: 0, y: 0, zoom: 0.28,
      tx: 0, ty: 0, tz: 0.28,
      lerping: false,
      dragging: false, dragMoved: false,
      dsx: 0, dsy: 0, csx: 0, csy: 0,
      initializedFor: "",
      hoverNode: null,
      selectedNodeId: null,
      highlight: null, // { id, until }
      ripples: []
    };

    function ensureDom() {
      if (!wrapEl) wrapEl = document.getElementById("treeWrap");
      if (!canvas) {
        canvas = document.getElementById("atlasCanvas");
        ctx = canvas ? canvas.getContext("2d") : null;
      }
      if (!mastersBoardEl) mastersBoardEl = document.getElementById("atlasMastersBoard");
      if (!inspectorEl) inspectorEl = document.getElementById("atlasInspectorPane");
      if (!selectEl) selectEl = document.getElementById("treeAtlasSelect");
    }

    function populateAtlasSelect() {
      ensureDom();
      if (!selectEl) return;
      if (selectEl.options.length === 0) {
        let html = `<optgroup label="Atlas Passive Trees (1.0.1)">`;
        for (const t of data.trees) {
          html += `<option value="${omen.escHtml(t.id)}">${omen.escHtml(t.shortName)} (${t.pointCap} pts)</option>`;
        }
        html += `</optgroup><optgroup label="Atlas Masters (4 pts each)">`;
        html += `<option value="masters">Atlas Masters (Hilda / Doryani / Jado)</option>`;
        html += `</optgroup>`;
        selectEl.innerHTML = html;
      }
      if (selectEl.value !== st.subTree) selectEl.value = st.subTree;
    }

    function resize() {
      ensureDom();
      if (!canvas || !ctx || !wrapEl) return;
      const r = wrapEl.getBoundingClientRect();
      if (r.width <= 10 || r.height <= 10) return;
      const dpr = window.devicePixelRatio || 1;
      canvas.width = Math.round(r.width * dpr);
      canvas.height = Math.round(r.height * dpr);
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    }

    function worldToScreen(wx, wy) {
      if (!wrapEl) return { x: 0, y: 0 };
      const r = wrapEl.getBoundingClientRect();
      return {
        x: (wx - cam.x) * cam.zoom + r.width / 2,
        y: (wy - cam.y) * cam.zoom + r.height / 2
      };
    }

    function screenToWorld(sx, sy) {
      if (!wrapEl) return { x: 0, y: 0 };
      const r = wrapEl.getBoundingClientRect();
      return {
        x: (sx - r.width / 2) / cam.zoom + cam.x,
        y: (sy - r.height / 2) / cam.zoom + cam.y
      };
    }

    function setCameraTarget(nx, ny, nz, smooth = true) {
      const clampedZ = Math.max(0.08, Math.min(1.15, nz));
      if (smooth) {
        cam.tx = nx;
        cam.ty = ny;
        cam.tz = clampedZ;
        cam.lerping = true;
        ensureAnim();
      } else {
        cam.x = cam.tx = nx;
        cam.y = cam.ty = ny;
        cam.zoom = cam.tz = clampedZ;
        cam.lerping = false;
      }
    }

    function fitNodes(nodes, pad = 92, smooth = true) {
      ensureDom();
      if (!nodes || !nodes.length || !wrapEl) return;
      const r = wrapEl.getBoundingClientRect();
      if (r.width <= 10 || r.height <= 10) return;
      let minX = Infinity, maxX = -Infinity, minY = Infinity, maxY = -Infinity;
      for (const n of nodes) {
        if (n.x < minX) minX = n.x;
        if (n.x > maxX) maxX = n.x;
        if (n.y < minY) minY = n.y;
        if (n.y > maxY) maxY = n.y;
      }
      const spanX = Math.max(420, maxX - minX);
      const spanY = Math.max(420, maxY - minY);
      const availW = Math.max(200, r.width - pad * 2);
      const availH = Math.max(200, r.height - pad * 2);
      const z = Math.max(0.10, Math.min(0.62, Math.min(availW / spanX, availH / spanY)));
      setCameraTarget((minX + maxX) / 2, (minY + maxY) / 2, z, smooth);
      cam.initializedFor = st.subTree;
    }

    function fitView(smooth = true) {
      if (st.subTree === "masters") return;
      const t = data.treeById[st.subTree];
      if (!t) return;
      fitNodes(t.nodes, 88, smooth);
      draw();
    }

    function flyToNode(treeId, nodeId, smooth = true) {
      if (st.subTree !== treeId) {
        selectSubTree(treeId, false);
      }
      const n = nodeMapByTree[treeId] && nodeMapByTree[treeId][nodeId];
      if (!n) return;
      cam.selectedNodeId = n.id;
      cam.highlight = { id: n.id, until: performance.now() + 5500 };
      cam.ripples.push({ x: n.x, y: n.y, start: performance.now(), color: "#e8c57b" });
      if (cam.ripples.length > 8) cam.ripples.shift();
      setCameraTarget(n.x, n.y, treeId === "core" ? 0.36 : 0.44, smooth);
      renderInspector();
      ensureAnim();
      draw();
    }

    function focusNext(smooth = true) {
      if (st.subTree === "masters") return;
      const nextId = getNextRecommendedId(st.subTree);
      if (nextId) {
        flyToNode(st.subTree, nextId, smooth);
      } else {
        fitView(smooth);
      }
    }

    function zoomBy(factor) {
      if (st.subTree === "masters") return;
      setCameraTarget(cam.x, cam.y, cam.zoom * factor, true);
    }

    function toggleNode(treeId, nodeId) {
      const t = data.treeById[treeId];
      const nmap = nodeMapByTree[treeId];
      if (!t || !nmap || !nmap[nodeId] || nodeId === t.startId) return;
      const node = nmap[nodeId];
      const alloc = getAllocSet(treeId);
      if (alloc.has(nodeId)) {
        alloc.delete(nodeId);
        const pruned = pruneDisconnected(treeId, alloc);
        setAllocSet(treeId, alloc);
        cam.ripples.push({ x: node.x, y: node.y, start: performance.now(), color: "#5b9ee6" });
        omen.showToast(`Removed ${node.name}${pruned > 0 ? ` (+${pruned} disconnected)` : ""} (${alloc.size}/${t.pointCap})`);
      } else {
        const path = shortestPathTo(treeId, nodeId, alloc);
        let added = 0;
        for (const pid of path) {
          if (!alloc.has(pid)) {
            alloc.add(pid);
            added++;
          }
        }
        if (!added) {
          alloc.add(nodeId);
          added = 1;
        }
        setAllocSet(treeId, alloc);
        cam.ripples.push({ x: node.x, y: node.y, start: performance.now(), color: "#48a870" });
        omen.showToast(`Allocated ${node.name}${added > 1 ? ` (+${added - 1} path)` : ""} (${alloc.size}/${t.pointCap})`);
      }
      cam.selectedNodeId = nodeId;
      renderInspector();
      ensureAnim();
      draw();
    }

    function takeNextRecommended() {
      if (st.subTree === "masters") return;
      const nextId = getNextRecommendedId(st.subTree);
      if (!nextId) {
        omen.showToast("All nodes on this Atlas tree are allocated!");
        return;
      }
      toggleNode(st.subTree, nextId);
      const afterNext = getNextRecommendedId(st.subTree);
      if (afterNext) {
        const n = nodeMapByTree[st.subTree][afterNext];
        if (n) setCameraTarget(n.x, n.y, Math.max(cam.zoom, st.subTree === "core" ? 0.30 : 0.38), true);
      }
    }

    function completeCurrentPhase() {
      if (st.subTree === "masters") return;
      const t = data.treeById[st.subTree];
      const ph = getActivePhase(st.subTree);
      if (!t || !ph) return;
      const alloc = getAllocSet(st.subTree);
      let added = 0;
      for (let i = 0; i < ph.end; i++) {
        const id = t.recommendedOrder[i];
        if (id && !alloc.has(id)) {
          alloc.add(id);
          added++;
        }
      }
      setAllocSet(st.subTree, alloc);
      renderInspector();
      draw();
      omen.showToast(added > 0 ? `Completed Phase ${ph.idx}: ${ph.title} (+${added} pts)` : `Phase ${ph.idx} already complete`);
    }

    function takeAllCurrentTree() {
      if (st.subTree === "masters") return;
      const t = data.treeById[st.subTree];
      if (!t) return;
      setAllocSet(st.subTree, new Set(t.recommendedOrder));
      renderInspector();
      fitView(true);
      omen.showToast(`Allocated all ${t.allocatableCount} pts on ${t.name}`);
    }

    function resetCurrentTree(btnEl) {
      if (st.subTree === "masters") return;
      const t = data.treeById[st.subTree];
      if (!t) return;
      const doReset = () => {
        setAllocSet(st.subTree, new Set());
        cam.selectedNodeId = null;
        renderInspector();
        fitView(true);
        omen.showToast(`Reset ${t.name} to 0/${t.pointCap}`);
      };
      if (btnEl && typeof omen.confirmTwice === "function") {
        omen.confirmTwice(btnEl, "Reset", doReset);
      } else {
        doReset();
      }
    }

    // Tooltip rendering (reuses #nodeTooltip for consistent obsidian-gold look)
    function showAtlasTooltip(node, clientX, clientY) {
      const tt = document.getElementById("nodeTooltip");
      if (!tt) return;
      if (!node) {
        tt.style.display = "none";
        return;
      }
      const t = data.treeById[st.subTree];
      const alloc = t ? getAllocSet(t.id) : new Set();
      const nextId = t ? getNextRecommendedId(t.id) : null;
      const isStart = node.kind === "start";
      const isAlloc = isStart || alloc.has(node.id);
      const isNext = node.id === nextId;

      const ttHdr = document.getElementById("ttHdr");
      if (ttHdr) {
        const ordTag = !isStart && node.order ? ` (#${node.order})` : "";
        ttHdr.textContent = `${node.name}${ordTag}`;
      }

      let html = "";
      if (node.stats && node.stats.length) {
        html += node.stats.map(s => `<div class="tt-stat">${omen.escHtml(s)}</div>`).join("");
      }
      if (node.variants && node.variants.length) {
        const pickedIdx = getChoiceIndex(node);
        const recIdx = getRecChoiceIndex(node);
        const picked = node.variants[pickedIdx];
        const rec = node.variants[recIdx];
        const presetLbl = st.preset === "endgame" ? "Juiced Endgame" : "Early Progression";
        html += `<div class="tt-note" style="border-color:rgba(157,124,224,0.52);color:#d7c6f7;">
          <b>Recommended (${presetLbl}):</b>
          <div style="margin-top:2px;color:#efe7ff;">${omen.escHtml((rec ? rec.stats : []).join(" · "))}</div>
          ${pickedIdx !== recIdx && picked ? `<div style="margin-top:3px;color:var(--gold-bright);">Your Pick: ${omen.escHtml(picked.stats.join(" · "))}</div>` : ""}
          ${node.recChoice && node.recChoice.note ? `<div style="margin-top:3px;color:var(--text-2);font-size:10.5px;">${omen.escHtml(node.recChoice.note)}</div>` : ""}
        </div>`;
      }
      if (!isStart && t) {
        const statusLbl = isAlloc ? "Allocated" : (isNext ? "Next Recommended Node" : `Recommended Order #${node.order} of ${t.allocatableCount}`);
        const phase = t.phases.find(p => node.order >= p.start && node.order <= p.end);
        html += `<div class="tt-note"><b>${omen.escHtml(statusLbl)}</b>${phase ? `<div style="color:var(--text-2);margin-top:2px;">Phase ${phase.idx}: ${omen.escHtml(phase.title)}</div>` : ""}</div>`;
        if (isAlloc) {
          html += `<div class="tt-hint">Click to unallocate (auto-prunes disconnected nodes)</div>`;
        } else {
          const path = shortestPathTo(t.id, node.id, alloc);
          const extra = Math.max(0, path.length - 1);
          html += `<div class="tt-hint">Click to allocate${extra > 0 ? ` (+${extra} path node${extra > 1 ? "s" : ""} automatically)` : ""}</div>`;
        }
      }

      const ttBody = document.getElementById("ttBody");
      if (ttBody) ttBody.innerHTML = html || `<div class="dim">Atlas Origin</div>`;
      tt.style.display = "block";
      const pad = 16;
      let left = clientX + pad;
      let top = clientY + pad;
      if (left + tt.offsetWidth > window.innerWidth - 10) left = clientX - tt.offsetWidth - pad;
      if (top + tt.offsetHeight > window.innerHeight - 10) top = clientY - tt.offsetHeight - pad;
      tt.style.left = Math.max(8, left) + "px";
      tt.style.top = Math.max(8, top) + "px";
    }

    // Canvas node radius helper (balanced screen size at every zoom)
    function getScreenNodeRadius(node, zoom) {
      const base = node.kind === "start" ? 44
        : (node.kind === "choice" || node.kind === "keystone" ? 38
          : (node.kind === "notable" ? 32 : 21));
      const minPx = node.kind === "start" ? 13 : (node.kind === "choice" || node.kind === "keystone" ? 10 : (node.kind === "notable" ? 8.5 : 5.5));
      const maxPx = node.kind === "start" ? 28 : (node.kind === "choice" || node.kind === "keystone" ? 24 : (node.kind === "notable" ? 20 : 14));
      return Math.max(minPx, Math.min(maxPx, base * zoom));
    }

    function drawPolygon(c, cx, cy, r, sides, rot = 0) {
      c.beginPath();
      for (let i = 0; i < sides; i++) {
        const a = rot + (i * Math.PI * 2) / sides;
        const px = cx + Math.cos(a) * r;
        const py = cy + Math.sin(a) * r;
        if (i === 0) c.moveTo(px, py);
        else c.lineTo(px, py);
      }
      c.closePath();
    }

    function draw() {
      if (!active || st.subTree === "masters") return;
      ensureDom();
      if (!canvas || !ctx || !wrapEl) return;
      const t = data.treeById[st.subTree];
      if (!t) return;
      const r = wrapEl.getBoundingClientRect();
      if (r.width <= 10 || r.height <= 10) return;

      const W = r.width;
      const H = r.height;
      const z = cam.zoom;
      const alloc = getAllocSet(t.id);
      const nextId = getNextRecommendedId(t.id);
      const nmap = nodeMapByTree[t.id];
      const now = performance.now();
      const searchHitId = (cam.highlight && now < cam.highlight.until) ? cam.highlight.id : null;

      // Obsidian void background + subtle atmospheric radial vignette
      ctx.clearRect(0, 0, W, H);
      const bgGrad = ctx.createRadialGradient(W * 0.5, H * 0.48, 20, W * 0.5, H * 0.5, Math.max(W, H) * 0.72);
      bgGrad.addColorStop(0, "#12151f");
      bgGrad.addColorStop(0.55, "#0b0d13");
      bgGrad.addColorStop(1, "#07080c");
      ctx.fillStyle = bgGrad;
      ctx.fillRect(0, 0, W, H);

      // Subtle origin astrolabe rings behind start node
      const startNode = nmap[t.startId];
      if (startNode) {
        const sp = worldToScreen(startNode.x, startNode.y);
        ctx.save();
        ctx.strokeStyle = "rgba(212, 164, 78, 0.08)";
        ctx.lineWidth = 1;
        for (const rad of [240, 520, 860]) {
          const sr = rad * z;
          if (sr > 24 && sr < Math.max(W, H) * 1.4) {
            ctx.beginPath();
            ctx.arc(sp.x, sp.y, sr, 0, Math.PI * 2);
            ctx.stroke();
          }
        }
        ctx.restore();
      }

      // Compute preview path if hovering an unallocated node
      const previewSet = new Set();
      if (cam.hoverNode && cam.hoverNode.kind !== "start" && !alloc.has(cam.hoverNode.id)) {
        const path = shortestPathTo(t.id, cam.hoverNode.id, alloc);
        for (const pid of path) previewSet.add(pid);
      }

      // 1. Draw Edges
      for (let i = 0; i < t.edges.length; i++) {
        const [aid, bid] = t.edges[i];
        const na = nmap[aid];
        const nb = nmap[bid];
        if (!na || !nb) continue;
        const pa = worldToScreen(na.x, na.y);
        const pb = worldToScreen(nb.x, nb.y);
        const aOwned = aid === t.startId || alloc.has(aid);
        const bOwned = bid === t.startId || alloc.has(bid);
        const isBothOwned = aOwned && bOwned;
        const isNextLink = (aOwned && bid === nextId) || (bOwned && aid === nextId);
        const isPreview = (previewSet.has(aid) && (bOwned || previewSet.has(bid))) ||
                          (previewSet.has(bid) && (aOwned || previewSet.has(aid)));

        ctx.beginPath();
        ctx.moveTo(pa.x, pa.y);
        ctx.lineTo(pb.x, pb.y);
        if (isBothOwned) {
          ctx.strokeStyle = "rgba(232, 197, 123, 0.88)";
          ctx.lineWidth = Math.max(2.2, 7.5 * z);
        } else if (isPreview) {
          ctx.strokeStyle = "rgba(91, 158, 230, 0.82)";
          ctx.lineWidth = Math.max(2.0, 6.5 * z);
        } else if (isNextLink) {
          ctx.strokeStyle = "rgba(72, 168, 112, 0.88)";
          ctx.lineWidth = Math.max(2.2, 7.0 * z);
        } else {
          ctx.strokeStyle = "rgba(130, 146, 174, 0.28)";
          ctx.lineWidth = Math.max(1.2, 4.0 * z);
        }
        ctx.stroke();
      }

      // 2. Draw Ripples
      const aliveRipples = [];
      for (const rp of cam.ripples) {
        const age = (now - rp.start) / 680;
        if (age >= 1) continue;
        aliveRipples.push(rp);
        const p = worldToScreen(rp.x, rp.y);
        ctx.save();
        ctx.beginPath();
        ctx.arc(p.x, p.y, (14 + age * 42), 0, Math.PI * 2);
        ctx.strokeStyle = rp.color || "#e8c57b";
        ctx.globalAlpha = (1 - age) * 0.72;
        ctx.lineWidth = 2.4;
        ctx.stroke();
        ctx.restore();
      }
      cam.ripples = aliveRipples;

      // 3. Draw Nodes
      const pulse = 0.5 + 0.5 * Math.sin(animTime * 4.4);
      for (let i = 0; i < t.nodes.length; i++) {
        const n = t.nodes[i];
        const p = worldToScreen(n.x, n.y);
        if (p.x < -60 || p.x > W + 60 || p.y < -60 || p.y > H + 60) continue;

        const isStart = n.kind === "start";
        const isAlloc = !isStart && alloc.has(n.id);
        const isNext = n.id === nextId;
        const isHover = cam.hoverNode && cam.hoverNode.id === n.id;
        const isSelected = cam.selectedNodeId === n.id;
        const isSearch = searchHitId === n.id;
        const isChoice = n.kind === "choice";
        const isPreview = previewSet.has(n.id);
        const rad = getScreenNodeRadius(n, z);

        // Outer halo for Next Recommended or Search Hit
        if (isNext || isSearch) {
          ctx.save();
          ctx.beginPath();
          ctx.arc(p.x, p.y, rad + 6 + pulse * 5, 0, Math.PI * 2);
          ctx.strokeStyle = isSearch ? `rgba(232, 197, 123, ${0.45 + pulse * 0.45})` : `rgba(72, 168, 112, ${0.42 + pulse * 0.45})`;
          ctx.lineWidth = 2.4;
          ctx.stroke();
          ctx.restore();
        }

        // Fill & Stroke palette
        let fill = "#171c28";
        let stroke = "rgba(155, 169, 194, 0.45)";
        let lw = 1.5;

        if (isStart) {
          fill = "#241d12";
          stroke = t.accent || "#d4a44e";
          lw = 2.6;
        } else if (isAlloc) {
          fill = isChoice ? "#34244d" : "#3a2d15";
          stroke = isChoice ? "#d8b4fe" : "#e8c57b";
          lw = 2.4;
        } else if (isNext) {
          fill = "#123022";
          stroke = "#52c480";
          lw = 2.4;
        } else if (isPreview) {
          fill = "#14263d";
          stroke = "#5b9ee6";
          lw = 2.1;
        } else if (isChoice) {
          fill = "#1d162c";
          stroke = "rgba(167, 139, 250, 0.72)";
          lw = 1.9;
        } else if (n.kind === "notable" || n.kind === "keystone") {
          fill = "#1a1f2d";
          stroke = "rgba(212, 164, 78, 0.48)";
          lw = 1.7;
        }

        if (isHover || isSelected) {
          stroke = "#f5dc9b";
          lw = Math.max(lw, 2.6);
        }

        ctx.save();
        if (isChoice) {
          drawPolygon(ctx, p.x, p.y, rad * 1.12, 4, 0);
        } else if (isStart) {
          drawPolygon(ctx, p.x, p.y, rad, 8, Math.PI / 8);
        } else if (n.kind === "notable" || n.kind === "keystone") {
          drawPolygon(ctx, p.x, p.y, rad, 6, Math.PI / 6);
        } else {
          ctx.beginPath();
          ctx.arc(p.x, p.y, rad, 0, Math.PI * 2);
        }
        ctx.fillStyle = fill;
        ctx.fill();
        ctx.lineWidth = lw;
        ctx.strokeStyle = stroke;
        ctx.stroke();

        // Inner core pip for allocated/choice/start
        if (isAlloc || isNext) {
          ctx.beginPath();
          ctx.arc(p.x, p.y, Math.max(2.5, rad * 0.32), 0, Math.PI * 2);
          ctx.fillStyle = isNext ? "#52c480" : (isChoice ? "#c4b5fd" : "#e8c57b");
          ctx.fill();
        }

        // Order number badge on nodes when zoomed comfortably or for next/notable/choice
        if (!isStart && (z >= 0.24 || isNext || isHover || isSelected)) {
          const fontPx = Math.max(9, Math.min(12, Math.round(rad * 0.72)));
          ctx.font = `700 ${fontPx}px "Segoe UI", system-ui, sans-serif`;
          ctx.textAlign = "center";
          ctx.textBaseline = "middle";
          ctx.fillStyle = isAlloc ? "#fff3cf" : (isNext ? "#c6f6d5" : (isChoice ? "#e9d8fd" : "#cbd5e1"));
          ctx.fillText(String(n.order), p.x, p.y + 0.5);
        }

        // Crisp node name label beneath major nodes when zoomed in enough
        const showLabel = isHover || isNext || isSelected || isSearch || (isStart && z >= 0.14) ||
          ((n.kind === "choice" || n.kind === "notable" || n.kind === "keystone") && z >= 0.32);
        if (showLabel) {
          const lbl = n.name.length > 26 ? `${n.name.slice(0, 24)}...` : n.name;
          ctx.font = `${isNext || isHover ? "700" : "600"} 11px "Segoe UI", system-ui, sans-serif`;
          const tw = ctx.measureText(lbl).width;
          const bx = p.x - tw / 2 - 5;
          const by = p.y + rad + 5;
          ctx.fillStyle = "rgba(8, 10, 15, 0.86)";
          ctx.fillRect(bx, by, tw + 10, 17);
          ctx.strokeStyle = isNext ? "rgba(72,168,112,0.65)" : (isChoice ? "rgba(167,139,250,0.45)" : "rgba(212,164,78,0.34)");
          ctx.lineWidth = 1;
          ctx.strokeRect(bx, by, tw + 10, 17);
          ctx.fillStyle = isNext ? "#86efac" : (isAlloc ? "#f3d58d" : "#e2e8f0");
          ctx.textAlign = "center";
          ctx.textBaseline = "middle";
          ctx.fillText(lbl, p.x, by + 8.5);
        }
        ctx.restore();
      }
    }

    function needsAnim() {
      if (!active || st.subTree === "masters" || document.hidden) return false;
      const now = performance.now();
      const hasHighlight = !!(cam.highlight && now < cam.highlight.until);
      if (cam.lerping || cam.ripples.length > 0 || hasHighlight) return true;
      return !!getNextRecommendedId(st.subTree);
    }

    function ensureAnim() {
      if (animRaf || !needsAnim()) return;
      lastFrameTs = 0;
      animRaf = requestAnimationFrame(tickAnim);
    }

    function tickAnim(ts) {
      animRaf = 0;
      if (!active || st.subTree === "masters") return;
      const dt = lastFrameTs ? Math.min(0.05, (ts - lastFrameTs) / 1000) : 0.016;
      lastFrameTs = ts;
      animTime = ts / 1000;
      if (cam.lerping) {
        const k = 1 - Math.exp(-11 * dt);
        cam.x += (cam.tx - cam.x) * k;
        cam.y += (cam.ty - cam.y) * k;
        cam.zoom += (cam.tz - cam.zoom) * k;
        if (Math.abs(cam.tx - cam.x) < 0.8 && Math.abs(cam.ty - cam.y) < 0.8 && Math.abs(cam.tz - cam.zoom) < 0.001) {
          cam.x = cam.tx;
          cam.y = cam.ty;
          cam.zoom = cam.tz;
          cam.lerping = false;
        }
      }
      draw();
      if (needsAnim()) animRaf = requestAnimationFrame(tickAnim);
    }

    function hitTest(sx, sy) {
      const t = data.treeById[st.subTree];
      if (!t) return null;
      let best = null;
      let bestDist = Infinity;
      for (const n of t.nodes) {
        const p = worldToScreen(n.x, n.y);
        const rad = getScreenNodeRadius(n, cam.zoom) + 5;
        const d = Math.hypot(sx - p.x, sy - p.y);
        if (d <= rad && d < bestDist) {
          best = n;
          bestDist = d;
        }
      }
      return best;
    }

    // =========================================================================
    // ATLAS MASTERS BOARD RENDERER (Hilda / Doryani / Jado)
    // =========================================================================
    function renderMastersBoard() {
      ensureDom();
      if (!mastersBoardEl) return;
      const isEndgame = st.preset === "endgame";

      const colsHtml = data.masters.map(m => {
        const picks = Array.isArray(st.masterPicks[m.id]) ? st.masterPicks[m.id] : [];
        const pickSet = new Set(picks);
        const recSet = new Set(isEndgame ? m.recommendedEndgame : m.recommendedEarly);
        const isActiveMaster = st.activeMaster === m.id;

        const tiersHtml = [1, 2, 3, 4].map(tier => {
          const tPassives = m.passives.filter(p => p.tier === tier);
          const cards = tPassives.map(p => {
            const on = pickSet.has(p.name);
            const rec = recSet.has(p.name);
            return `<button type="button" class="atlas-master-node${on ? " is-picked" : ""}${rec ? " is-rec" : ""}" data-master="${omen.escHtml(m.id)}" data-passive="${omen.escHtml(p.name)}">
              <div class="atlas-master-node-top">
                <span class="atlas-master-node-name">${omen.escHtml(p.name)}</span>
                <span class="atlas-master-badges">
                  ${rec ? `<span class="pill pill-green pill-xs">Rec</span>` : ""}
                  ${on ? `<span class="pill pill-amber pill-xs">Active</span>` : ""}
                </span>
              </div>
              <div class="atlas-master-node-stats">${p.stats.map(s => `<div>${omen.escHtml(s)}</div>`).join("")}</div>
            </button>`;
          }).join("");
          return `<div class="atlas-master-tier">
            <div class="atlas-master-tier-lbl">Tier ${tier}</div>
            <div class="atlas-master-tier-list">${cards}</div>
          </div>`;
        }).join("");

        return `<div class="atlas-master-col${isActiveMaster ? " is-active-master" : ""}">
          <div class="atlas-master-hdr" style="--m-accent:${omen.escHtml(m.accent)};">
            <div>
              <div class="atlas-master-title">${omen.escHtml(m.name)}</div>
              <div class="atlas-master-role">${omen.escHtml(m.role)}</div>
            </div>
            <span class="pill ${picks.length === 4 ? "pill-green" : "pill-amber"} pill-xs num">${picks.length} / ${m.maxPoints}</span>
          </div>
          <div class="atlas-master-actions">
            <button type="button" class="btn btn-sm ${isActiveMaster ? "btn-brass" : "btn-ghost"}" data-set-active-master="${omen.escHtml(m.id)}">${isActiveMaster ? "Active Master" : "Set Active"}</button>
            <button type="button" class="btn btn-sm btn-ghost" data-apply-master-rec="${omen.escHtml(m.id)}">Apply ${isEndgame ? "Endgame" : "Early"} 4-pt</button>
          </div>
          <div class="atlas-master-why">${omen.escHtml(m.whenToUse)}</div>
          <div class="atlas-master-tiers">${tiersHtml}</div>
        </div>`;
      }).join("");

      mastersBoardEl.innerHTML = `
        <div class="atlas-masters-head">
          <div>
            <div class="atlas-masters-title">Atlas Masters — Patch 1.0.1 (Conquerors of Wraeclast)</div>
            <div class="dim" style="font-size:11.5px;">Allocate 4 passives per Master (1 Master active at a time, freely swappable before opening maps). Shared across all builds.</div>
          </div>
          <button type="button" id="applyAllMastersRecBtn" class="btn btn-sm btn-brass">Apply Recommended to All 3</button>
        </div>
        <div class="atlas-masters-grid">${colsHtml}</div>
      `;

      const applyAllBtn = document.getElementById("applyAllMastersRecBtn");
      if (applyAllBtn) {
        applyAllBtn.onclick = () => {
          for (const m of data.masters) {
            st.masterPicks[m.id] = (isEndgame ? m.recommendedEndgame : m.recommendedEarly).slice();
          }
          saveState();
          renderMastersBoard();
          renderInspector();
          omen.showToast(`Applied ${isEndgame ? "Juiced Endgame" : "Early Progression"} 4-pt setups to all 3 Atlas Masters`);
        };
      }

      mastersBoardEl.querySelectorAll("[data-set-active-master]").forEach(btn => {
        btn.onclick = () => {
          const mid = btn.dataset.setActiveMaster;
          if (data.masterById[mid]) {
            st.activeMaster = mid;
            saveState();
            renderMastersBoard();
            renderInspector();
            omen.showToast(`Active Atlas Master set to ${data.masterById[mid].name}`);
          }
        };
      });

      mastersBoardEl.querySelectorAll("[data-apply-master-rec]").forEach(btn => {
        btn.onclick = () => {
          const mid = btn.dataset.applyMasterRec;
          const m = data.masterById[mid];
          if (!m) return;
          st.masterPicks[mid] = (isEndgame ? m.recommendedEndgame : m.recommendedEarly).slice();
          saveState();
          renderMastersBoard();
          renderInspector();
          omen.showToast(`Applied recommended 4-pt setup for ${m.name}`);
        };
      });

      mastersBoardEl.querySelectorAll(".atlas-master-node").forEach(btn => {
        btn.onclick = () => {
          const mid = btn.dataset.master;
          const pname = btn.dataset.passive;
          const m = data.masterById[mid];
          if (!m) return;
          const picks = Array.isArray(st.masterPicks[mid]) ? st.masterPicks[mid].slice() : [];
          const idx = picks.indexOf(pname);
          if (idx >= 0) {
            picks.splice(idx, 1);
          } else {
            if (picks.length >= m.maxPoints) {
              omen.showToast(`${m.name} is at ${m.maxPoints}/${m.maxPoints} pts — uncheck a passive first.`);
              return;
            }
            picks.push(pname);
          }
          st.masterPicks[mid] = picks;
          saveState();
          renderMastersBoard();
          renderInspector();
        };
      });
    }

    // =========================================================================
    // RIGHT INSPECTOR RAIL RENDERER (Quick Pills, Next Directive, Choices, Order)
    // =========================================================================
    function renderInspector() {
      ensureDom();
      if (!inspectorEl) return;

      const pillsHtml = data.trees.map(t => {
        const cnt = getAllocSet(t.id).size;
        const isCur = st.subTree === t.id;
        return `<button type="button" class="atlas-tree-pill${isCur ? " active" : ""}" data-atlas-sub="${omen.escHtml(t.id)}" style="--t-accent:${omen.escHtml(t.accent)};">
          <span>${omen.escHtml(t.shortName)}</span>
          <span class="num atlas-pill-cnt">${cnt}/${t.pointCap}</span>
        </button>`;
      }).join("") + `<button type="button" class="atlas-tree-pill${st.subTree === "masters" ? " active" : ""}" data-atlas-sub="masters" style="--t-accent:#e8c57b;">
        <span>Masters</span>
        <span class="num atlas-pill-cnt">3x4</span>
      </button>`;

      const presetBarHtml = `
        <div class="atlas-preset-row">
          <span class="dim" style="font-size:10.5px;text-transform:uppercase;letter-spacing:0.06em;white-space:nowrap;">Strategy</span>
          <div class="seg-group atlas-preset-seg">
            <button type="button" class="seg-btn${st.preset === "early" ? " active" : ""}" data-atlas-preset="early">Early Climb</button>
            <button type="button" class="seg-btn${st.preset === "endgame" ? " active" : ""}" data-atlas-preset="endgame">Endgame</button>
          </div>
        </div>
      `;

      let bodyHtml = "";
      if (st.subTree === "masters") {
        const activeM = data.masterById[st.activeMaster] || data.masters[0];
        const activePicks = st.masterPicks[activeM.id] || [];
        bodyHtml = `
          <div class="active-step-card atlas-next-card">
            <div class="atlas-card-kicker">Active Atlas Master</div>
            <div class="atlas-card-title">${omen.escHtml(activeM.name)}</div>
            <div class="dim" style="font-size:11px;margin-top:2px;">${omen.escHtml(activeM.role)} · ${activePicks.length}/4 pts selected</div>
            <div class="atlas-master-summary-list">
              ${activePicks.map(p => `<div class="atlas-master-summary-chip">${omen.escHtml(p)}</div>`).join("") || `<div class="dim">No passives selected yet.</div>`}
            </div>
          </div>
          <div class="subbox" style="font-size:11px;line-height:1.45;">
            <b>Progression Swap Order (All Builds):</b>
            <div style="margin-top:4px;"><b>1. Hilda's Hunting</b> while climbing Waystones &amp; building Tablet pools.</div>
            <div style="margin-top:3px;"><b>2. Doryani's Science</b> when pushing T15-T16s safely (guaranteed Irradiation + extra Revive or Citadel reveal).</div>
            <div style="margin-top:3px;"><b>3. Jado's Spycraft</b> once your build deletes T16s for maximum Exceptional Items &amp; Lineage Supports.</div>
          </div>
        `;
      } else {
        const t = data.treeById[st.subTree];
        const alloc = getAllocSet(t.id);
        const pct = Math.round((alloc.size / Math.max(1, t.allocatableCount)) * 100);
        const nextId = getNextRecommendedId(t.id);
        const nextNode = nextId ? nodeMapByTree[t.id][nextId] : null;
        const activePh = getActivePhase(t.id);
        const inspectNode = (cam.selectedNodeId && nodeMapByTree[t.id][cam.selectedNodeId]) || nextNode;

        let nextCardHtml = "";
        if (nextNode) {
          const recIdx = getRecChoiceIndex(nextNode);
          const recStats = (nextNode.variants && nextNode.variants[recIdx]) ? nextNode.variants[recIdx].stats : [];
          nextCardHtml = `
            <div id="atlasNextCard" class="active-step-card atlas-next-card" role="button" tabindex="0" data-fly-node="${omen.escHtml(nextNode.id)}">
              <div class="atlas-card-kicker">Next Recommended · #${nextNode.order} of ${t.allocatableCount}</div>
              <div class="atlas-card-title">${omen.escHtml(nextNode.name)}</div>
              <div class="atlas-card-stats">${(nextNode.stats || []).slice(0, 2).map(s => `<div>${omen.escHtml(s)}</div>`).join("")}</div>
              ${recStats.length ? `<div class="atlas-card-choice"><b>Pick (${st.preset === "endgame" ? "Endgame" : "Early"}):</b> ${omen.escHtml(recStats.join(" · "))}</div>` : ""}
            </div>
          `;
        } else {
          nextCardHtml = `
            <div class="active-step-card atlas-next-card">
              <div class="atlas-card-kicker">Tree Complete</div>
              <div class="atlas-card-title">${omen.escHtml(t.name)} (${alloc.size}/${t.pointCap})</div>
              <div class="dim" style="font-size:11px;margin-top:2px;">All ${t.allocatableCount} recommended passives allocated.</div>
            </div>
          `;
        }

        // Interactive Multi-Choice picker when inspecting/selecting a variant node
        let choiceInspectorHtml = "";
        if (inspectNode && inspectNode.variants && inspectNode.variants.length) {
          const curPick = getChoiceIndex(inspectNode);
          const recPick = getRecChoiceIndex(inspectNode);
          const opts = inspectNode.variants.map((v, vi) => {
            const isSel = vi === curPick;
            const isRec = vi === recPick;
            return `<button type="button" class="atlas-choice-opt${isSel ? " is-picked" : ""}" data-choice-node="${omen.escHtml(inspectNode.id)}" data-choice-idx="${vi}">
              <span class="atlas-choice-txt">${omen.escHtml(v.stats.join(" · "))}</span>
              ${isRec ? `<span class="pill pill-green pill-xs">Rec</span>` : ""}
            </button>`;
          }).join("");
          choiceInspectorHtml = `
            <div class="atlas-choice-box">
              <div class="atlas-choice-hdr">
                <b>Choice: ${omen.escHtml(inspectNode.name)}</b>
                <span class="pill pill-xs">Select 1</span>
              </div>
              ${inspectNode.recChoice && inspectNode.recChoice.note ? `<div class="dim" style="font-size:10.5px;margin:2px 0 6px;">${omen.escHtml(inspectNode.recChoice.note)}</div>` : ""}
              <div class="atlas-choice-list">${opts}</div>
            </div>
          `;
        }

        const phasesHtml = t.phases.map(ph => {
          const phaseIds = t.recommendedOrder.slice(ph.start - 1, ph.end);
          const doneCnt = phaseIds.filter(id => alloc.has(id)).length;
          const isDone = doneCnt === phaseIds.length;
          const isCurrent = activePh && activePh.idx === ph.idx && !isDone;
          const rows = phaseIds.map(id => {
            const n = nodeMapByTree[t.id][id];
            if (!n) return "";
            const owned = alloc.has(id);
            const isNxt = id === nextId;
            const isChoice = n.kind === "choice";
            const recPick = isChoice ? n.variants[getChoiceIndex(n)] : null;
            const shortChoice = recPick ? recPick.stats[0] : "";
            return `<div class="atlas-order-row${owned ? " is-done" : ""}${isNxt ? " is-next" : ""}" data-fly-node="${omen.escHtml(id)}">
              <button type="button" class="atlas-order-chk${owned ? " is-done" : ""}" data-toggle-node="${omen.escHtml(id)}" title="Toggle allocation for ${omen.escHtml(n.name)}" aria-label="Toggle ${omen.escHtml(n.name)}">${owned ? "x" : ""}</button>
              <span class="atlas-order-num num">#${n.order}</span>
              <div class="atlas-order-info">
                <div class="atlas-order-name">${omen.escHtml(n.name)}${isChoice ? ` <span class="atlas-choice-tag">Choice</span>` : ""}</div>
                ${shortChoice ? `<div class="atlas-order-sub">${omen.escHtml(shortChoice.length > 52 ? shortChoice.slice(0, 50) + "..." : shortChoice)}</div>` : ""}
              </div>
            </div>`;
          }).join("");

          return `<details class="atlas-phase-card${isCurrent ? " is-active" : ""}${isDone ? " is-done" : ""}" ${isCurrent ? "open" : ""}>
            <summary class="atlas-phase-sum" data-focus-phase="${ph.idx}">
              <div class="atlas-phase-sum-left">
                <span class="atlas-phase-idx num">P${ph.idx}</span>
                <span class="atlas-phase-title">${omen.escHtml(ph.title)}</span>
              </div>
              <span class="pill ${isDone ? "pill-green" : (isCurrent ? "pill-amber" : "")} pill-xs num">${doneCnt}/${phaseIds.length}</span>
            </summary>
            <div class="atlas-phase-why">${omen.escHtml(ph.why)}</div>
            <div class="atlas-order-list">${rows}</div>
          </details>`;
        }).join("");

        bodyHtml = `
          <div class="atlas-prog-head">
            <div class="atlas-prog-top">
              <div>
                <div class="atlas-prog-name">${omen.escHtml(t.name)}</div>
                <div class="dim" style="font-size:10.5px;">Universal Patch 1.0.1 Order · Shared Across All Builds</div>
              </div>
              <span class="pill ${alloc.size >= t.pointCap ? "pill-green" : "pill-amber"} pill-xs num">${alloc.size} / ${t.pointCap}</span>
            </div>
            <div class="progress-track" style="margin:6px 0 8px;">
              <div class="progress-fill" style="transform:scaleX(${(pct / 100).toFixed(3)});"></div>
            </div>
            <div class="atlas-action-bar">
              <button type="button" id="atlasTakeNextBtn" class="btn btn-sm btn-brass">+1 Next</button>
              <button type="button" id="atlasDonePhaseBtn" class="btn btn-sm btn-ghost">Done Phase</button>
              <button type="button" id="atlasTakeAllBtn" class="btn btn-sm btn-ghost">Fill All</button>
              <button type="button" id="atlasResetBtn" class="btn btn-sm btn-ghost">Reset</button>
            </div>
            <div class="atlas-unlock-hint">${omen.escHtml(t.unlockHint)}</div>
          </div>
          ${nextCardHtml}
          ${choiceInspectorHtml}
          <div class="atlas-phases-wrap">${phasesHtml}</div>
        `;
      }

      inspectorEl.innerHTML = `
        <div class="atlas-rail-top">
          <div class="atlas-rail-hdr">
            <span class="card-title" style="font-size:12.5px;">Endgame Atlas Trees</span>
            <span class="pill pill-amber pill-xs">1.0.1</span>
          </div>
          <div class="atlas-pills-grid">${pillsHtml}</div>
          ${presetBarHtml}
        </div>
        <div class="atlas-rail-scroll">${bodyHtml}</div>
      `;

      // Bind inspector interactions
      inspectorEl.querySelectorAll("[data-atlas-sub]").forEach(btn => {
        btn.onclick = () => selectSubTree(btn.dataset.atlasSub, true);
      });
      inspectorEl.querySelectorAll("[data-atlas-preset]").forEach(btn => {
        btn.onclick = () => {
          const nextPreset = btn.dataset.atlasPreset;
          if (nextPreset === "early" || nextPreset === "endgame") {
            st.preset = nextPreset;
            saveState();
            renderInspector();
            if (st.subTree === "masters") renderMastersBoard();
            else draw();
            omen.showToast(`Atlas Strategy switched to ${nextPreset === "endgame" ? "Juiced Endgame" : "Early Climb"}`);
          }
        };
      });

      const tnBtn = document.getElementById("atlasTakeNextBtn");
      if (tnBtn) tnBtn.onclick = takeNextRecommended;
      const dpBtn = document.getElementById("atlasDonePhaseBtn");
      if (dpBtn) dpBtn.onclick = completeCurrentPhase;
      const taBtn = document.getElementById("atlasTakeAllBtn");
      if (taBtn) taBtn.onclick = takeAllCurrentTree;
      const rsBtn = document.getElementById("atlasResetBtn");
      if (rsBtn) rsBtn.onclick = (e) => resetCurrentTree(e.currentTarget);

      inspectorEl.querySelectorAll("[data-toggle-node]").forEach(btn => {
        btn.onclick = (e) => {
          e.stopPropagation();
          toggleNode(st.subTree, btn.dataset.toggleNode);
        };
      });
      inspectorEl.querySelectorAll("[data-fly-node]").forEach(row => {
        row.onclick = () => flyToNode(st.subTree, row.dataset.flyNode, true);
      });
      inspectorEl.querySelectorAll(".atlas-phase-card").forEach(det => {
        det.addEventListener("toggle", () => {
          if (!det.open || st.subTree === "masters") return;
          const t = data.treeById[st.subTree];
          const sum = det.querySelector("[data-focus-phase]");
          const pidx = sum ? Number(sum.dataset.focusPhase) : 0;
          const ph = t && t.phases.find(p => p.idx === pidx);
          if (!ph) return;
          const nmap = nodeMapByTree[t.id] || {};
          const phNodes = t.recommendedOrder.slice(ph.start - 1, ph.end).map(id => nmap[id]).filter(Boolean);
          if (phNodes.length) fitNodes(phNodes, 110, true);
        });
      });
      inspectorEl.querySelectorAll("[data-choice-node]").forEach(btn => {
        btn.onclick = () => {
          const nid = btn.dataset.choiceNode;
          const idx = Number(btn.dataset.choiceIdx);
          if (Number.isInteger(idx)) {
            st.choices[nid] = idx;
            saveState();
            renderInspector();
            draw();
            omen.showToast("Saved Atlas node choice");
          }
        };
      });
    }

    function selectSubTree(subId, smooth = true) {
      if (subId !== "masters" && !data.treeById[subId]) return;
      st.subTree = subId;
      cam.hoverNode = null;
      cam.selectedNodeId = null;
      saveState();
      populateAtlasSelect();
      syncCanvasVisibility();
      renderInspector();
      if (subId === "masters") {
        showAtlasTooltip(null);
        renderMastersBoard();
      } else {
        resize();
        fitView(smooth);
        ensureAnim();
      }
    }

    function syncCanvasVisibility() {
      ensureDom();
      const isMasters = st.subTree === "masters";
      if (canvas) canvas.style.display = (active && !isMasters) ? "block" : "none";
      if (mastersBoardEl) mastersBoardEl.style.display = (active && isMasters) ? "flex" : "none";
      const atlasLeg = document.getElementById("atlasLegendBr");
      if (atlasLeg) atlasLeg.style.display = (active && !isMasters) ? "flex" : "none";
      const zoomDock = document.querySelector("#tab-tree .canvas-zoom-bl");
      if (zoomDock) zoomDock.style.display = (active && isMasters) ? "none" : "";
      const fitBtn = document.getElementById("fitBuildBtn");
      if (fitBtn) fitBtn.style.display = (active && isMasters) ? "none" : "";
    }

    function bindCanvasEvents() {
      if (eventsBound) return;
      eventsBound = true;
      ensureDom();
      populateAtlasSelect();

      if (selectEl) {
        selectEl.onchange = () => selectSubTree(selectEl.value, true);
      }

      if (canvas) {
        canvas.addEventListener("mousedown", (e) => {
          if (!active || st.subTree === "masters") return;
          cam.lerping = false;
          cam.dragging = true;
          cam.dragMoved = false;
          cam.dsx = e.clientX;
          cam.dsy = e.clientY;
          cam.csx = cam.x;
          cam.csy = cam.y;
          if (wrapEl) wrapEl.classList.add("dragging");
        });

        canvas.addEventListener("wheel", (e) => {
          if (!active || st.subTree === "masters") return;
          e.preventDefault();
          e.stopPropagation();
          cam.lerping = false;
          const r = canvas.getBoundingClientRect();
          const before = screenToWorld(e.clientX - r.left, e.clientY - r.top);
          const factor = e.deltaY < 0 ? 1.15 : 0.87;
          cam.zoom = Math.max(0.08, Math.min(1.15, cam.zoom * factor));
          const after = screenToWorld(e.clientX - r.left, e.clientY - r.top);
          cam.x += (before.x - after.x);
          cam.y += (before.y - after.y);
          draw();
        }, { passive: false });
      }

      window.addEventListener("mousemove", (e) => {
        if (!active || st.subTree === "masters") return;
        if (cam.dragging) {
          const dx = e.clientX - cam.dsx;
          const dy = e.clientY - cam.dsy;
          if (Math.hypot(dx, dy) > 4) cam.dragMoved = true;
          cam.x = cam.csx - dx / cam.zoom;
          cam.y = cam.csy - dy / cam.zoom;
          showAtlasTooltip(null);
          draw();
          return;
        }
        if (canvas && e.target === canvas) {
          const r = canvas.getBoundingClientRect();
          const hit = hitTest(e.clientX - r.left, e.clientY - r.top);
          if (hit !== cam.hoverNode) {
            cam.hoverNode = hit;
            draw();
          }
          showAtlasTooltip(hit, e.clientX, e.clientY);
        } else {
          if (cam.hoverNode) {
            cam.hoverNode = null;
            draw();
          }
          showAtlasTooltip(null);
        }
      });

      window.addEventListener("mouseup", (e) => {
        if (!cam.dragging) return;
        cam.dragging = false;
        if (wrapEl) wrapEl.classList.remove("dragging");
        if (!cam.dragMoved && active && st.subTree !== "masters" && canvas && e.target === canvas) {
          const r = canvas.getBoundingClientRect();
          const hit = hitTest(e.clientX - r.left, e.clientY - r.top);
          if (hit && hit.kind !== "start") {
            toggleNode(st.subTree, hit.id);
          }
        }
      });
    }

    function setActive(on) {
      active = !!on;
      bindCanvasEvents();
      ensureDom();
      populateAtlasSelect();

      if (selectEl) selectEl.style.display = active ? "inline-block" : "none";
      if (inspectorEl) inspectorEl.style.display = active ? "flex" : "none";
      syncCanvasVisibility();

      if (active) {
        renderInspector();
        if (st.subTree === "masters") {
          renderMastersBoard();
        } else {
          resize();
          if (cam.initializedFor !== st.subTree) {
            fitView(false);
          } else {
            draw();
          }
          ensureAnim();
        }
      } else {
        showAtlasTooltip(null);
        if (animRaf) {
          cancelAnimationFrame(animRaf);
          animRaf = 0;
        }
      }
    }

    // Search across all 7 Atlas trees + 36 Atlas Masters passives
    function search(query) {
      const q = String(query || "").trim().toLowerCase();
      if (!q) return [];
      const tokens = q.split(/\s+/).filter(Boolean);
      const hits = [];

      for (const t of data.trees) {
        for (const n of t.nodes) {
          if (n.kind === "start") continue;
          const vStr = (n.variants || []).map(v => v.stats.join(" ")).join(" ");
          const hay = `${n.name} ${t.name} ${t.shortName} ${(n.stats || []).join(" ")} ${vStr}`.toLowerCase();
          if (!tokens.every(tk => hay.includes(tk))) continue;
          let score = 0;
          const nl = n.name.toLowerCase();
          if (nl === q) score += 200;
          else if (nl.startsWith(q)) score += 120;
          else if (nl.includes(q)) score += 75;
          if (n.kind === "choice" || n.kind === "keystone") score += 35;
          else if (n.kind === "notable") score += 20;
          hits.push({
            kind: "atlasNode",
            treeId: t.id,
            treeLabel: t.shortName,
            nodeId: n.id,
            name: n.name,
            badge: `${t.shortName} #${n.order}`,
            stat: (n.stats && n.stats[0]) || "Atlas Passive",
            score
          });
        }
      }

      for (const m of data.masters) {
        for (const p of m.passives) {
          const hay = `${p.name} ${m.name} t${p.tier} ${p.stats.join(" ")}`.toLowerCase();
          if (!tokens.every(tk => hay.includes(tk))) continue;
          let score = p.name.toLowerCase().includes(q) ? 100 : 40;
          hits.push({
            kind: "masterPassive",
            masterId: m.id,
            name: p.name,
            badge: `${m.name.split("'")[0]} T${p.tier}`,
            stat: p.stats[0] || "Atlas Master Passive",
            score
          });
        }
      }

      hits.sort((a, b) => b.score - a.score || a.name.localeCompare(b.name));
      return hits.slice(0, 10);
    }

    function flyToSearchHit(hit) {
      if (!hit) return;
      if (hit.kind === "masterPassive") {
        selectSubTree("masters", false);
      } else if (hit.kind === "atlasNode") {
        flyToNode(hit.treeId, hit.nodeId, true);
      }
    }

    return {
      isActive: () => active,
      setActive,
      selectSubTree,
      fitView,
      focusNext,
      zoomBy,
      resize,
      draw,
      search,
      flyToSearchHit,
      getActiveSubTreeId: () => st.subTree
    };
  };
})();
