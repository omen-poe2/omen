/* ============================================================================
 * Omen v7.0.0 — Path of Exile 2 Passive Tree Astrolabe Canvas Engine
 * Zero-dependency, HiDPI-crisp, 60fps HTML5 Canvas visual engine strictly
 * dedicated to the 5,009-Node PoE 2 Passive Tree Astrolabe:
 *   - Forged Wraeclast obsidian-slate backdrop & antique-brass 360° bezel
 *   - Multi-pass burnished gold / sapphire / emerald / amethyst conduits
 *   - Ornate passive sockets, notables, keystones, class starts & jewel frames
 *   - Sleek Wraeclast obsidian floating callout cards with smart clamping
 * Exports: window.OMEN_ASTROLABE
 * ============================================================================ */
(() => {
  "use strict";

  // --------------------------------------------------------------------------
  // Authentic Path of Exile 2 Wraeclast Palette & Typography
  // --------------------------------------------------------------------------
  const FONT_SANS = '"Inter", "Segoe UI", system-ui, -apple-system, sans-serif';
  const FONT_MONO = '"JetBrains Mono", "Cascadia Code", Consolas, monospace';

  const THEMES = {
    // Burnished Wraeclast Gold — Allocated Paths, Class Starts & Active Focus
    gold: {
      core: "#e8c57b",
      highlight: "#fff3d1",
      mid: "rgba(210, 166, 82, 0.34)",
      outer: "rgba(184, 138, 58, 0.14)",
      auraRgb: "210, 166, 82",
      fillInner: "#271f13",
      fillOuter: "#0e1017",
      ringOuter: "rgba(226, 188, 112, 0.72)",
      label: "#f0dbb0"
    },
    // Forged Wraeclast Ember — Optional Warm Amber Accent
    ember: {
      core: "#d98445",
      highlight: "#fde6cc",
      mid: "rgba(217, 132, 69, 0.30)",
      outer: "rgba(180, 96, 42, 0.13)",
      auraRgb: "217, 132, 69",
      fillInner: "#281911",
      fillOuter: "#0f0e15",
      ringOuter: "rgba(224, 152, 92, 0.70)",
      label: "#f3cfa9"
    },
    // Breach Orchid Pink — Target / Planned Guide Route
    guide: {
      core: "#e879c8",
      highlight: "#fce7f6",
      mid: "rgba(232, 121, 200, 0.34)",
      outer: "rgba(196, 78, 168, 0.14)",
      auraRgb: "232, 121, 200",
      fillInner: "#2b1326",
      fillOuter: "#110b13",
      ringOuter: "rgba(240, 146, 214, 0.78)",
      label: "#f9cef0"
    },
    // Viridian Emerald — Next Recommended Passive Node
    next: {
      core: "#52c480",
      highlight: "#d1fae5",
      mid: "rgba(82, 196, 128, 0.32)",
      outer: "rgba(52, 152, 94, 0.14)",
      auraRgb: "82, 196, 128",
      fillInner: "#10241b",
      fillOuter: "#0b1215",
      ringOuter: "rgba(104, 212, 148, 0.78)",
      label: "#b7eed0"
    },
    // Arcane Sapphire-Violet — Opt-in Tree Heatmap Hotspots
    power: {
      core: "#8fa8ff",
      highlight: "#e8eeff",
      mid: "rgba(143, 168, 255, 0.34)",
      outer: "rgba(102, 130, 224, 0.14)",
      auraRgb: "143, 168, 255",
      fillInner: "#161d34",
      fillOuter: "#0c0f19",
      ringOuter: "rgba(156, 178, 255, 0.76)",
      label: "#d8e2ff"
    },
    // Ice Cyan / Teal — Weapon Set I (Unmistakably distinct from Crimson Refund & Gold!)
    weapon1: {
      core: "#22d3ee",
      highlight: "#cffafe",
      mid: "rgba(34, 211, 238, 0.34)",
      outer: "rgba(8, 145, 178, 0.14)",
      auraRgb: "34, 211, 238",
      fillInner: "#0d252e",
      fillOuter: "#091117",
      ringOuter: "rgba(56, 224, 245, 0.80)",
      label: "#a5f3fc"
    },
    // Amethyst Violet — Weapon Set II (Distinct from Cyan Set I, Sapphire Heatmap & Crimson Refund!)
    weapon2: {
      core: "#a78bfa",
      highlight: "#ede9fe",
      mid: "rgba(167, 139, 250, 0.34)",
      outer: "rgba(124, 58, 237, 0.14)",
      auraRgb: "167, 139, 250",
      fillInner: "#1e1634",
      fillOuter: "#0e0c18",
      ringOuter: "rgba(182, 158, 252, 0.80)",
      label: "#ddd6fe"
    },
    // Vivid Forged Crimson — Dedicated strictly to Off-Target Refund Nodes
    refund: {
      core: "#ef4444",
      highlight: "#fee2e2",
      mid: "rgba(239, 68, 68, 0.36)",
      outer: "rgba(200, 38, 38, 0.16)",
      auraRgb: "239, 68, 68",
      fillInner: "#2d1115",
      fillOuter: "#13090c",
      ringOuter: "rgba(248, 113, 113, 0.86)",
      label: "#fecaca"
    },
    // Disabled State — Muted Forged Crimson
    disabled: {
      core: "#cf4c4c",
      highlight: "#f9cbcb",
      mid: "rgba(207, 76, 76, 0.28)",
      outer: "rgba(164, 48, 48, 0.12)",
      auraRgb: "207, 76, 76",
      fillInner: "#241316",
      fillOuter: "#100c11",
      ringOuter: "rgba(218, 96, 96, 0.64)",
      label: "#f1b2b2"
    },
    // Quiet Forged Iron-Slate — Inactive Passive Tree
    inactive: {
      core: "rgba(125, 140, 168, 0.30)",
      highlight: "rgba(156, 170, 196, 0.24)",
      mid: "rgba(105, 118, 144, 0.16)",
      outer: "rgba(86, 98, 122, 0.08)",
      auraRgb: "125, 140, 168",
      fillInner: "#161b27",
      fillOuter: "#121620",
      ringOuter: "rgba(125, 140, 168, 0.30)",
      label: "#8d99ae"
    }
  };
  // Legacy alias so callers passing theme: "cyan" resolve to Arcane Sapphire
  THEMES.cyan = THEMES.guide;

  // Remap legacy neon hex accents into authentic PoE 2 Wraeclast colors
  const LEGACY_ACCENT_REMAP = {
    "#e056fd": THEMES.power.core,
    "#e879f9": THEMES.power.core,
    "#4fd1ff": THEMES.guide.core,
    "#5ef2d6": THEMES.next.core,
    "#f5cc7a": THEMES.gold.core
  };

  // Subtle deterministic ambient dust glints (antique parchment-gold & forged silver)
  const AMBIENT_GLINTS = [
    { x: 0.08, y: 0.18, s: 2.5, a: 0.18, brass: true },
    { x: 0.14, y: 0.72, s: 2.0, a: 0.13, brass: false },
    { x: 0.21, y: 0.11, s: 1.9, a: 0.15, brass: true },
    { x: 0.28, y: 0.89, s: 2.3, a: 0.14, brass: false },
    { x: 0.76, y: 0.13, s: 2.2, a: 0.15, brass: false },
    { x: 0.87, y: 0.24, s: 1.9, a: 0.15, brass: true },
    { x: 0.91, y: 0.68, s: 2.5, a: 0.18, brass: true },
    { x: 0.79, y: 0.86, s: 2.0, a: 0.14, brass: false },
    { x: 0.06, y: 0.48, s: 1.8, a: 0.13, brass: true },
    { x: 0.94, y: 0.44, s: 1.9, a: 0.13, brass: false },
    { x: 0.35, y: 0.06, s: 1.7, a: 0.13, brass: true },
    { x: 0.66, y: 0.94, s: 1.9, a: 0.14, brass: true }
  ];

  // --------------------------------------------------------------------------
  // Math & Canvas Helpers
  // --------------------------------------------------------------------------
  function clamp(v, lo, hi) {
    return v < lo ? lo : (v > hi ? hi : v);
  }

  function finite(v, fallback) {
    return typeof v === "number" && Number.isFinite(v) ? v : fallback;
  }

  function roundRectPath(ctx, x, y, w, h, r) {
    const rad = Math.max(0, Math.min(r, w * 0.5, h * 0.5));
    ctx.beginPath();
    if (typeof ctx.roundRect === "function") {
      ctx.roundRect(x, y, w, h, rad);
      return;
    }
    ctx.moveTo(x + rad, y);
    ctx.lineTo(x + w - rad, y);
    ctx.quadraticCurveTo(x + w, y, x + w, y + rad);
    ctx.lineTo(x + w, y + h - rad);
    ctx.quadraticCurveTo(x + w, y + h, x + w - rad, y + h);
    ctx.lineTo(x + rad, y + h);
    ctx.quadraticCurveTo(x, y + h, x, y + h - rad);
    ctx.lineTo(x, y + rad);
    ctx.quadraticCurveTo(x, y, x + rad, y);
    ctx.closePath();
  }

  function resolveTheme(kindOrState) {
    switch (String(kindOrState || "").toLowerCase()) {
      case "allocated":
      case "start":
      case "gold":
        return THEMES.gold;
      case "ember":
      case "amber":
        return THEMES.ember;
      case "next":
      case "emerald":
        return THEMES.next;
      case "guide":
      case "planned":
      case "sapphire":
      case "cyan":
        return THEMES.guide;
      case "power":
      case "amethyst":
      case "violet":
      case "magenta":
        return THEMES.power;
      case "weapon1":
      case "ws1":
      case "teal":
        return THEMES.weapon1;
      case "weapon2":
      case "ws2":
      case "cobalt":
        return THEMES.weapon2;
      case "refund":
      case "crimson":
        return THEMES.refund;
      case "disabled":
        return THEMES.disabled;
      default:
        return THEMES.inactive;
    }
  }

  function normalizeAccentColor(raw) {
    if (!raw) return THEMES.gold.core;
    const trimmed = String(raw).trim();
    if (!trimmed) return THEMES.gold.core;
    const lo = trimmed.toLowerCase();
    if (LEGACY_ACCENT_REMAP[lo]) return LEGACY_ACCENT_REMAP[lo];
    if (lo !== "inactive" && lo !== "bg") {
      const themed = resolveTheme(lo);
      if (themed !== THEMES.inactive) return themed.core;
    }
    return trimmed;
  }

  // Subtle engraved antique-brass inner compass engraving for the Passive Tree hub
  function drawInnerAstrolabeCompass(ctx, cx, cy, radius, alpha) {
    if (!ctx || !Number.isFinite(radius) || radius < 8 || alpha <= 0.005) return;
    ctx.save();
    ctx.translate(cx, cy);

    // Subtle concentric antique-brass compass rings
    const ringScales = [1.0, 0.88, 0.58, 0.28];
    const ringAlphas = [0.28, 0.16, 0.13, 0.16];
    for (let i = 0; i < ringScales.length; i++) {
      ctx.beginPath();
      ctx.arc(0, 0, radius * ringScales[i], 0, Math.PI * 2);
      ctx.strokeStyle = `rgba(200, 158, 79, ${(ringAlphas[i] * alpha).toFixed(3)})`;
      ctx.lineWidth = i === 0 ? 1.15 : 0.85;
      ctx.stroke();
    }

    // Engraved 12-point radial compass ticks inside the central hub
    ctx.beginPath();
    for (let i = 0; i < 12; i++) {
      const a = (i * Math.PI) / 6;
      const rIn = radius * (i % 3 === 0 ? 0.28 : 0.58);
      ctx.moveTo(Math.cos(a) * rIn, Math.sin(a) * rIn);
      ctx.lineTo(Math.cos(a) * radius, Math.sin(a) * radius);
    }
    ctx.strokeStyle = `rgba(200, 158, 79, ${(0.16 * alpha).toFixed(3)})`;
    ctx.lineWidth = 0.8;
    ctx.stroke();

    // Small engraved center brass pivot pip
    ctx.beginPath();
    ctx.arc(0, 0, Math.max(2.0, radius * 0.048), 0, Math.PI * 2);
    ctx.fillStyle = `rgba(218, 178, 102, ${(0.32 * alpha).toFixed(3)})`;
    ctx.fill();

    ctx.restore();
  }

  // --------------------------------------------------------------------------
  // 1. drawAstrolabeBackdrop(ctx, w, h, camX, camY, zoom, opts)
  // --------------------------------------------------------------------------
  function drawAstrolabeBackdrop(ctx, w, h, camX, camY, zoom, opts) {
    if (!ctx || !Number.isFinite(w) || !Number.isFinite(h) || w <= 0 || h <= 0) return;
    const o = opts || {};
    const z = Number.isFinite(zoom) && zoom > 0 ? zoom : 1;
    const useParallax = o.parallax !== false;

    // Gentle parallax drift calibrated for the 5,009-node Passive Tree camera
    const rawDx = useParallax ? -finite(camX, 0) * z * 0.04 : 0;
    const rawDy = useParallax ? -finite(camY, 0) * z * 0.04 : 0;
    const maxDrift = Math.min(w, h) * 0.09;
    const driftX = clamp(rawDx, -maxDrift, maxDrift);
    const driftY = clamp(rawDy, -maxDrift, maxDrift);

    const cx = w * 0.5 + driftX;
    const cy = h * 0.5 + driftY;
    const minDim = Math.min(w, h);
    const R = minDim * 0.46;

    ctx.save();

    // 1. Deep forged Wraeclast obsidian-slate base gradient (#0e121b -> #07090d)
    const bgGrad = ctx.createRadialGradient(cx, cy, R * 0.04, w * 0.5, h * 0.5, Math.max(w, h) * 0.78);
    bgGrad.addColorStop(0, "#0e121b");
    bgGrad.addColorStop(0.42, "#0b0e16");
    bgGrad.addColorStop(0.78, "#080b10");
    bgGrad.addColorStop(1, "#07090d");
    ctx.fillStyle = bgGrad;
    ctx.fillRect(0, 0, w, h);

    // 2. Subtle warm parchment-gold center vignette (authentic Wraeclast parchment sheen)
    const parchmentGlow = ctx.createRadialGradient(cx, cy, 0, cx, cy, R * 1.08);
    parchmentGlow.addColorStop(0, "rgba(212, 174, 106, 0.056)");
    parchmentGlow.addColorStop(0.48, "rgba(186, 146, 78, 0.022)");
    parchmentGlow.addColorStop(1, "rgba(7, 9, 13, 0)");
    ctx.fillStyle = parchmentGlow;
    ctx.fillRect(0, 0, w, h);

    // 3. Restrained ambient dust glints in warm antique brass & forged silver
    if (o.starfield !== false) {
      ctx.lineWidth = 0.8;
      for (let i = 0; i < AMBIENT_GLINTS.length; i++) {
        const st = AMBIENT_GLINTS[i];
        const sx = st.x * w + driftX * 0.35;
        const sy = st.y * h + driftY * 0.35;
        const arm = st.s;
        ctx.strokeStyle = st.brass
          ? `rgba(212, 174, 106, ${st.a})`
          : `rgba(156, 168, 190, ${st.a})`;
        ctx.beginPath();
        ctx.moveTo(sx - arm, sy);
        ctx.lineTo(sx + arm, sy);
        ctx.moveTo(sx, sy - arm);
        ctx.lineTo(sx, sy + arm);
        ctx.stroke();
      }
    }

    // 4. Outer meridian crosshairs & 30-degree astrolabe bearing hairlines
    const farSpan = Math.hypot(w, h) * 0.72;
    ctx.beginPath();
    ctx.moveTo(cx - farSpan, cy);
    ctx.lineTo(cx + farSpan, cy);
    ctx.moveTo(cx, cy - farSpan);
    ctx.lineTo(cx, cy + farSpan);
    ctx.strokeStyle = "rgba(200, 158, 79, 0.105)";
    ctx.lineWidth = 0.85;
    ctx.stroke();

    ctx.beginPath();
    for (let deg = 30; deg < 180; deg += 30) {
      if (deg === 90) continue;
      const rad = (deg * Math.PI) / 180;
      const dx = Math.cos(rad) * farSpan;
      const dy = Math.sin(rad) * farSpan;
      ctx.moveTo(cx - dx, cy - dy);
      ctx.lineTo(cx + dx, cy + dy);
    }
    ctx.strokeStyle = "rgba(200, 158, 79, 0.062)";
    ctx.lineWidth = 0.75;
    ctx.stroke();

    // 5. Concentric engraved antique-brass 360° astrolabe bezel rings
    const rOuter = R;                  // 0.46 * minDim
    const rBezelMid = minDim * 0.43;   // 0.43 * minDim
    const rInnerBezel = minDim * 0.38; // 0.38 * minDim
    const rMid = minDim * 0.26;        // 0.26 * minDim
    const rCore = minDim * 0.14;       // 0.14 * minDim

    // Subtle antique-brass bezel band sheen
    ctx.beginPath();
    ctx.arc(cx, cy, (rOuter + rBezelMid) * 0.5, 0, Math.PI * 2);
    ctx.strokeStyle = "rgba(200, 158, 79, 0.042)";
    ctx.lineWidth = Math.max(2, rOuter - rBezelMid);
    ctx.stroke();

    const rings = [
      { rad: rOuter * 1.016, alpha: 0.18, width: 0.85 },
      { rad: rOuter,         alpha: 0.36, width: 1.35 },
      { rad: rBezelMid,      alpha: 0.28, width: 1.05 },
      { rad: rInnerBezel,    alpha: 0.24, width: 0.95 },
      { rad: rMid,           alpha: 0.11, width: 0.85 },
      { rad: rCore,          alpha: 0.13, width: 0.85 }
    ];
    for (let i = 0; i < rings.length; i++) {
      const rg = rings[i];
      ctx.beginPath();
      ctx.arc(cx, cy, rg.rad, 0, Math.PI * 2);
      ctx.strokeStyle = `rgba(200, 158, 79, ${rg.alpha})`;
      ctx.lineWidth = rg.width;
      ctx.stroke();
    }

    // 6. Batched 360-degree antique-brass tick marks along the outer bezel (3 stroke calls total)
    const tickOuter = rOuter - 1.5;
    const microInner = rOuter - Math.max(3.5, (rOuter - rBezelMid) * 0.36);
    const medInner = rOuter - Math.max(6.0, (rOuter - rBezelMid) * 0.68);
    const majorInner = rBezelMid - Math.max(3.5, (rBezelMid - rInnerBezel) * 0.18);

    // 1° micro ticks
    ctx.beginPath();
    for (let deg = 0; deg < 360; deg++) {
      if (deg % 5 === 0) continue;
      const a = (deg * Math.PI) / 180;
      const ca = Math.cos(a), sa = Math.sin(a);
      ctx.moveTo(cx + ca * microInner, cy + sa * microInner);
      ctx.lineTo(cx + ca * tickOuter, cy + sa * tickOuter);
    }
    ctx.strokeStyle = "rgba(200, 158, 79, 0.24)";
    ctx.lineWidth = 0.75;
    ctx.stroke();

    // 5° medium ticks
    ctx.beginPath();
    for (let deg = 0; deg < 360; deg += 5) {
      if (deg % 15 === 0) continue;
      const a = (deg * Math.PI) / 180;
      const ca = Math.cos(a), sa = Math.sin(a);
      ctx.moveTo(cx + ca * medInner, cy + sa * medInner);
      ctx.lineTo(cx + ca * tickOuter, cy + sa * tickOuter);
    }
    ctx.strokeStyle = "rgba(200, 158, 79, 0.31)";
    ctx.lineWidth = 0.95;
    ctx.stroke();

    // 15° major ticks
    ctx.beginPath();
    for (let deg = 0; deg < 360; deg += 15) {
      const a = (deg * Math.PI) / 180;
      const ca = Math.cos(a), sa = Math.sin(a);
      ctx.moveTo(cx + ca * majorInner, cy + sa * majorInner);
      ctx.lineTo(cx + ca * (rOuter + 1.5), cy + sa * (rOuter + 1.5));
    }
    ctx.strokeStyle = "rgba(200, 158, 79, 0.38)";
    ctx.lineWidth = 1.25;
    ctx.stroke();

    // Engraved brass rivets at 45° compass bearings on the bezel
    ctx.fillStyle = "rgba(216, 176, 98, 0.38)";
    for (let deg = 0; deg < 360; deg += 45) {
      const a = (deg * Math.PI) / 180;
      const pr = (rBezelMid + rInnerBezel) * 0.5;
      ctx.beginPath();
      ctx.arc(cx + Math.cos(a) * pr, cy + Math.sin(a) * pr, deg % 90 === 0 ? 2.0 : 1.3, 0, Math.PI * 2);
      ctx.fill();
    }

    // 7. Subtle engraved octagonal geometry inside inner bezel
    ctx.strokeStyle = "rgba(200, 158, 79, 0.078)";
    ctx.lineWidth = 0.85;
    for (let rotIdx = 0; rotIdx < 2; rotIdx++) {
      const baseA = rotIdx * (Math.PI / 8);
      ctx.beginPath();
      for (let i = 0; i <= 8; i++) {
        const a = baseA + (i * Math.PI) / 4;
        const px = cx + Math.cos(a) * rInnerBezel;
        const py = cy + Math.sin(a) * rInnerBezel;
        if (i === 0) ctx.moveTo(px, py);
        else ctx.lineTo(px, py);
      }
      ctx.stroke();
    }

    // Optional central antique-brass compass engraving on main tree view
    if (o.showMandala !== false) {
      const mRad = finite(o.mandalaRadius, rCore * 0.82);
      const mCx = finite(o.mandalaX, cx);
      const mCy = finite(o.mandalaY, cy);
      drawInnerAstrolabeCompass(ctx, mCx, mCy, mRad, finite(o.mandalaAlpha, 0.65));
    }

    ctx.restore();
  }

  // --------------------------------------------------------------------------
  // 2. drawConstellationEdge(ctx, x1, y1, x2, y2, style)
  // --------------------------------------------------------------------------
  function traceConduit(ctx, x1, y1, x2, y2, style) {
    ctx.beginPath();
    if (style && style.arc) {
      const a = style.arc;
      ctx.arc(a.cx, a.cy, a.r, a.a1, a.a2, Boolean(a.ccw));
      return;
    }
    if (style && Number.isFinite(style.cpX) && Number.isFinite(style.cpY)) {
      ctx.moveTo(x1, y1);
      ctx.quadraticCurveTo(style.cpX, style.cpY, x2, y2);
      return;
    }
    if (style && style.curved) {
      const dx = x2 - x1;
      const dy = y2 - y1;
      const dist = Math.hypot(dx, dy);
      if (dist > 1) {
        const bend = typeof style.curved === "number" ? style.curved : dist * 0.16;
        const mx = (x1 + x2) * 0.5 - (dy / dist) * bend;
        const my = (y1 + y2) * 0.5 + (dx / dist) * bend;
        ctx.moveTo(x1, y1);
        ctx.quadraticCurveTo(mx, my, x2, y2);
        return;
      }
    }
    ctx.moveTo(x1, y1);
    ctx.lineTo(x2, y2);
  }

  function drawConstellationEdge(ctx, x1, y1, x2, y2, style) {
    if (!ctx) return;
    if (!Number.isFinite(x1) || !Number.isFinite(y1) || !Number.isFinite(x2) || !Number.isFinite(y2)) return;
    if (Math.abs(x2 - x1) < 0.01 && Math.abs(y2 - y1) < 0.01) return;

    const st = style || {};
    const kind = String(st.kind || "inactive").toLowerCase();
    const alpha = clamp(finite(st.alpha, 1), 0, 1);
    if (alpha <= 0.005) return;

    const widthScale = clamp(finite(st.widthScale, 1), 0.35, 3.0);
    const customW = Number.isFinite(st.width) ? st.width : null;
    const isDashed = Boolean(st.dashed || kind === "ghost" || kind === "dashed");
    const dashPattern = Array.isArray(st.dashed) ? st.dashed : [5, 4.5];

    ctx.save();
    ctx.lineCap = "round";
    ctx.lineJoin = "round";
    if (alpha < 0.999) ctx.globalAlpha *= alpha;

    // Fast path for quiet forged iron-slate inactive edges (1 stroke pass for 60fps atlas)
    if (kind === "inactive" || kind === "bg") {
      traceConduit(ctx, x1, y1, x2, y2, st);
      ctx.strokeStyle = st.color || "rgba(105, 118, 144, 0.22)";
      ctx.lineWidth = customW !== null ? customW : 1.15 * widthScale;
      if (isDashed) ctx.setLineDash(dashPattern);
      ctx.stroke();
      ctx.restore();
      return;
    }

    const theme = resolveTheme(kind === "ghost" || kind === "dashed" ? (st.theme || "guide") : kind);
    const coreW = customW !== null
      ? customW
      : (kind === "allocated" || kind === "power" || kind === "next" ? 2.5 : 2.15) * widthScale;
    const haloW = Math.max(coreW * 2.55, 6.2 * widthScale);

    // Pass 1: Soft outer ambient halo (zero shadowBlur overhead)
    if (!isDashed) {
      traceConduit(ctx, x1, y1, x2, y2, st);
      ctx.strokeStyle = theme.outer;
      ctx.lineWidth = haloW * 1.3;
      ctx.stroke();
    }

    // Pass 2: Medium luminous aura halo
    traceConduit(ctx, x1, y1, x2, y2, st);
    ctx.strokeStyle = theme.mid;
    ctx.lineWidth = haloW;
    if (isDashed) ctx.setLineDash(dashPattern);
    ctx.stroke();

    // Pass 3: Crisp burnished core conduit
    traceConduit(ctx, x1, y1, x2, y2, st);
    ctx.strokeStyle = st.color || theme.core;
    ctx.lineWidth = coreW;
    if (isDashed) ctx.setLineDash(dashPattern);
    ctx.stroke();

    // Pass 4: Refined inner highlight filament on solid hero conduits
    if (!isDashed && coreW >= 1.8 && kind !== "disabled") {
      ctx.save();
      ctx.globalAlpha *= 0.44;
      traceConduit(ctx, x1, y1, x2, y2, st);
      ctx.strokeStyle = theme.highlight;
      ctx.lineWidth = Math.max(0.7, coreW * 0.32);
      ctx.stroke();
      ctx.restore();
    }

    ctx.restore();
  }

  // --------------------------------------------------------------------------
  // Vector Inner Passive Medallion Glyphs (Clean Engraved Craft)
  // --------------------------------------------------------------------------
  function drawInnerGlyph(ctx, x, y, r, glyph, color, strokeWidth) {
    const s = r * 0.56;
    if (s < 2.2) return;
    ctx.save();
    ctx.strokeStyle = color;
    ctx.fillStyle = color;
    ctx.lineWidth = Math.max(1.1, finite(strokeWidth, r * 0.105));
    ctx.lineCap = "round";
    ctx.lineJoin = "round";

    const g = String(glyph || "star").toLowerCase();

    if (g === "bolt" || g === "projectile" || g === "bow") {
      ctx.beginPath();
      ctx.moveTo(x - s * 0.82, y + s * 0.82);
      ctx.lineTo(x + s * 0.82, y - s * 0.82);
      ctx.moveTo(x + s * 0.18, y - s * 0.82);
      ctx.lineTo(x + s * 0.82, y - s * 0.82);
      ctx.lineTo(x + s * 0.82, y - s * 0.18);
      ctx.moveTo(x - s * 0.78, y + s * 0.34);
      ctx.lineTo(x - s * 0.42, y + s * 0.42);
      ctx.lineTo(x - s * 0.34, y + s * 0.78);
      ctx.stroke();
    } else if (g === "lightning") {
      ctx.beginPath();
      ctx.moveTo(x + s * 0.24, y - s * 0.92);
      ctx.lineTo(x - s * 0.46, y + s * 0.04);
      ctx.lineTo(x + s * 0.06, y + s * 0.04);
      ctx.lineTo(x - s * 0.24, y + s * 0.92);
      ctx.lineTo(x + s * 0.48, y - s * 0.08);
      ctx.lineTo(x - s * 0.06, y - s * 0.08);
      ctx.closePath();
      ctx.globalAlpha *= 0.92;
      ctx.stroke();
    } else if (g === "wind") {
      ctx.beginPath();
      for (let i = 0; i < 3; i++) {
        const a0 = (i * 2 * Math.PI) / 3 - Math.PI / 2;
        ctx.moveTo(x + Math.cos(a0) * s * 0.18, y + Math.sin(a0) * s * 0.18);
        ctx.quadraticCurveTo(
          x + Math.cos(a0 + 0.65) * s * 0.78,
          y + Math.sin(a0 + 0.65) * s * 0.78,
          x + Math.cos(a0 + 1.35) * s * 0.88,
          y + Math.sin(a0 + 1.35) * s * 0.88
        );
      }
      ctx.stroke();
    } else if (g === "mark") {
      ctx.beginPath();
      ctx.moveTo(x - s * 0.88, y);
      ctx.quadraticCurveTo(x, y - s * 0.68, x + s * 0.88, y);
      ctx.quadraticCurveTo(x, y + s * 0.68, x - s * 0.88, y);
      ctx.stroke();
      ctx.beginPath();
      ctx.arc(x, y, s * 0.28, 0, Math.PI * 2);
      ctx.fill();
    } else if (g === "burst" || g === "fire") {
      ctx.beginPath();
      for (let i = 0; i < 8; i++) {
        const a = (i * Math.PI) / 4;
        const len = i % 2 === 0 ? s * 0.92 : s * 0.56;
        ctx.moveTo(x + Math.cos(a) * s * 0.24, y + Math.sin(a) * s * 0.24);
        ctx.lineTo(x + Math.cos(a) * len, y + Math.sin(a) * len);
      }
      ctx.stroke();
      ctx.beginPath();
      ctx.arc(x, y, s * 0.26, 0, Math.PI * 2);
      ctx.fill();
    } else if (g === "frost" || g === "cold") {
      ctx.beginPath();
      for (let i = 0; i < 6; i++) {
        const a = (i * Math.PI) / 3;
        ctx.moveTo(x, y);
        ctx.lineTo(x + Math.cos(a) * s * 0.86, y + Math.sin(a) * s * 0.86);
      }
      ctx.stroke();
      ctx.beginPath();
      ctx.arc(x, y, s * 0.22, 0, Math.PI * 2);
      ctx.fill();
    } else if (g === "shield") {
      ctx.beginPath();
      ctx.moveTo(x, y - s * 0.86);
      ctx.lineTo(x + s * 0.72, y - s * 0.44);
      ctx.lineTo(x + s * 0.58, y + s * 0.34);
      ctx.lineTo(x, y + s * 0.88);
      ctx.lineTo(x - s * 0.58, y + s * 0.34);
      ctx.lineTo(x - s * 0.72, y - s * 0.44);
      ctx.closePath();
      ctx.stroke();
    } else if (g === "spirit" || g === "life") {
      ctx.beginPath();
      ctx.moveTo(x, y - s * 0.88);
      ctx.quadraticCurveTo(x + s * 0.55, y - s * 0.15, x, y + s * 0.88);
      ctx.quadraticCurveTo(x - s * 0.55, y - s * 0.15, x, y - s * 0.88);
      ctx.moveTo(x - s * 0.82, y + s * 0.10);
      ctx.quadraticCurveTo(x, y - s * 0.38, x + s * 0.82, y + s * 0.10);
      ctx.stroke();
    } else if (g === "jewel") {
      ctx.beginPath();
      ctx.moveTo(x, y - s * 0.68);
      ctx.lineTo(x + s * 0.68, y);
      ctx.lineTo(x, y + s * 0.68);
      ctx.lineTo(x - s * 0.68, y);
      ctx.closePath();
      ctx.stroke();
      ctx.beginPath();
      ctx.arc(x, y, Math.max(1.2, s * 0.2), 0, Math.PI * 2);
      ctx.fill();
    } else {
      // Engraved 4-point celestial compass star
      ctx.beginPath();
      const outer = s * 0.90;
      const inner = s * 0.26;
      for (let i = 0; i < 8; i++) {
        const a = (i * Math.PI) / 4 - Math.PI / 2;
        const rad = i % 2 === 0 ? outer : inner;
        const px = x + Math.cos(a) * rad;
        const py = y + Math.sin(a) * rad;
        if (i === 0) ctx.moveTo(px, py);
        else ctx.lineTo(px, py);
      }
      ctx.closePath();
      ctx.stroke();
      ctx.beginPath();
      ctx.arc(x, y, Math.max(1.3, s * 0.22), 0, Math.PI * 2);
      ctx.fill();
    }

    ctx.restore();
  }

  // --------------------------------------------------------------------------
  // 3. drawConstellationNode(ctx, x, y, r, style)
  // --------------------------------------------------------------------------
  function drawConstellationNode(ctx, x, y, r, style) {
    if (!ctx || !Number.isFinite(x) || !Number.isFinite(y) || !Number.isFinite(r) || r <= 0) return;
    const st = style || {};
    const state = String(st.state || "inactive").toLowerCase();
    const kind = String(st.kind || "small").toLowerCase();
    const pulse = finite(st.pulse, 0.5);
    const powerPct = finite(st.powerPct, 0);
    const hasPower = state === "power" || (powerPct > 0.001 && state !== "allocated" && state !== "disabled" && state !== "refund" && state !== "weapon1" && state !== "weapon2");

    // Fast path for quiet forged iron-slate inactive small sockets (zero gradient allocation for 60fps!)
    if (state === "inactive" && kind === "small" && !hasPower && !st.label) {
      ctx.save();
      ctx.beginPath();
      ctx.arc(x, y, r, 0, Math.PI * 2);
      ctx.fillStyle = "#121620";
      ctx.fill();
      ctx.strokeStyle = "rgba(125, 140, 168, 0.30)";
      ctx.lineWidth = Math.max(0.95, r * 0.16);
      ctx.stroke();
      if (r >= 4) {
        ctx.beginPath();
        ctx.arc(x, y, Math.max(1.2, r * 0.24), 0, Math.PI * 2);
        ctx.fillStyle = "rgba(125, 140, 168, 0.26)";
        ctx.fill();
      }
      ctx.restore();
      return;
    }

    const theme = st.theme && THEMES[st.theme]
      ? THEMES[st.theme]
      : resolveTheme(state === "hovered" ? (st.baseState || "gold") : state);

    ctx.save();

    // 1. Ambient Radial Glow Aura
    if (hasPower) {
      const pNorm = powerPct > 1 ? clamp(powerPct / 6.0, 0.25, 1) : clamp(powerPct || 0.72, 0.25, 1);
      const auraR = r * (2.05 + pNorm * 0.8);
      const pg = ctx.createRadialGradient(x, y, r * 0.22, x, y, auraR);
      pg.addColorStop(0, `rgba(${THEMES.power.auraRgb}, ${(0.32 + pNorm * 0.20).toFixed(3)})`);
      pg.addColorStop(0.55, `rgba(${THEMES.power.auraRgb}, ${(0.13 + pNorm * 0.09).toFixed(3)})`);
      pg.addColorStop(1, `rgba(${THEMES.power.auraRgb}, 0)`);
      ctx.fillStyle = pg;
      ctx.beginPath();
      ctx.arc(x, y, auraR, 0, Math.PI * 2);
      ctx.fill();
    } else if (state !== "inactive") {
      const auraMult = (kind === "keystone" || kind === "notable" || kind === "start") ? 2.15 : 1.85;
      const auraR = r * auraMult + (state === "hovered" ? 4 : 0);
      const auraAlpha = state === "hovered" ? 0.44 : (state === "next" ? 0.40 : 0.34);
      const ag = ctx.createRadialGradient(x, y, r * 0.2, x, y, auraR);
      ag.addColorStop(0, `rgba(${theme.auraRgb}, ${auraAlpha})`);
      ag.addColorStop(0.55, `rgba(${theme.auraRgb}, ${(auraAlpha * 0.34).toFixed(3)})`);
      ag.addColorStop(1, `rgba(${theme.auraRgb}, 0)`);
      ctx.fillStyle = ag;
      ctx.beginPath();
      ctx.arc(x, y, auraR, 0, Math.PI * 2);
      ctx.fill();
    }

    // 2. Pulsing Orbital Ring for "next" / "hovered" / "selected"
    if (state === "next" || state === "hovered" || st.selected) {
      const ringR = r + (state === "next" ? (3.5 + pulse * 3.6) : 4.2);
      ctx.beginPath();
      ctx.arc(x, y, ringR, 0, Math.PI * 2);
      ctx.strokeStyle = state === "hovered"
        ? "rgba(255, 243, 209, 0.72)"
        : `rgba(${theme.auraRgb}, ${(0.44 + pulse * 0.36).toFixed(3)})`;
      ctx.lineWidth = state === "hovered" ? 1.5 : 1.35;
      ctx.stroke();
    }

    // 3. Primary Socket Geometry by Node Kind
    const effectiveTheme = hasPower && state !== "allocated" ? THEMES.power : theme;
    const isQuietInactive = state === "inactive" && !hasPower;
    const strokeCol = isQuietInactive ? "rgba(125, 140, 168, 0.30)" : effectiveTheme.core;

    if (kind === "jewel") {
      // Crisp rotated diamond jewel socket with beveled inner facet
      const kr = r * 1.12;
      ctx.beginPath();
      ctx.moveTo(x, y - kr);
      ctx.lineTo(x + kr, y);
      ctx.lineTo(x, y + kr);
      ctx.lineTo(x - kr, y);
      ctx.closePath();

      const jg = ctx.createRadialGradient(x, y - kr * 0.2, 0, x, y, kr);
      jg.addColorStop(0, isQuietInactive ? "#181d2a" : effectiveTheme.fillInner);
      jg.addColorStop(1, isQuietInactive ? "#121620" : "#0b0e15");
      ctx.fillStyle = jg;
      ctx.fill();
      ctx.strokeStyle = state === "hovered" ? "#fff3d1" : strokeCol;
      ctx.lineWidth = isQuietInactive ? 1.35 : 2.1;
      ctx.stroke();

      // Inner diamond bevel facet
      const ir = kr * 0.62;
      ctx.beginPath();
      ctx.moveTo(x, y - ir);
      ctx.lineTo(x + ir, y);
      ctx.lineTo(x, y + ir);
      ctx.lineTo(x - ir, y);
      ctx.closePath();
      ctx.strokeStyle = isQuietInactive ? "rgba(125, 140, 168, 0.26)" : effectiveTheme.ringOuter;
      ctx.lineWidth = 1.0;
      ctx.stroke();

      // Center jewel glint
      ctx.beginPath();
      ctx.arc(x, y, Math.max(1.6, r * 0.2), 0, Math.PI * 2);
      ctx.fillStyle = isQuietInactive ? "rgba(140, 154, 180, 0.36)" : effectiveTheme.highlight;
      ctx.fill();
    } else if (kind === "keystone") {
      // Ornate double-notched Wraeclast keystone medallion with 4 cardinal diamond ticks
      const outerR = r + Math.max(3.2, r * 0.22);
      ctx.beginPath();
      ctx.arc(x, y, outerR, 0, Math.PI * 2);
      ctx.strokeStyle = isQuietInactive ? "rgba(125, 140, 168, 0.28)" : effectiveTheme.ringOuter;
      ctx.lineWidth = 1.35;
      ctx.stroke();

      const tickCol = isQuietInactive ? "rgba(125, 140, 168, 0.36)" : effectiveTheme.core;
      ctx.fillStyle = tickCol;
      for (let i = 0; i < 4; i++) {
        const a = (i * Math.PI) / 2;
        const tx = x + Math.cos(a) * outerR;
        const ty = y + Math.sin(a) * outerR;
        const d = Math.max(2.2, r * 0.16);
        ctx.beginPath();
        ctx.moveTo(tx + Math.cos(a) * d, ty + Math.sin(a) * d);
        ctx.lineTo(tx - Math.sin(a) * d * 0.65, ty + Math.cos(a) * d * 0.65);
        ctx.lineTo(tx - Math.cos(a) * d, ty - Math.sin(a) * d);
        ctx.lineTo(tx + Math.sin(a) * d * 0.65, ty - Math.cos(a) * d * 0.65);
        ctx.closePath();
        ctx.fill();
      }

      ctx.beginPath();
      ctx.arc(x, y, r, 0, Math.PI * 2);
      const kg = ctx.createRadialGradient(x, y - r * 0.18, r * 0.08, x, y, r);
      kg.addColorStop(0, isQuietInactive ? "#191f2d" : effectiveTheme.fillInner);
      kg.addColorStop(1, isQuietInactive ? "#121620" : "#0b0e15");
      ctx.fillStyle = kg;
      ctx.fill();
      ctx.strokeStyle = state === "hovered" ? "#fff3d1" : strokeCol;
      ctx.lineWidth = isQuietInactive ? 1.5 : 2.35;
      ctx.stroke();

      drawInnerGlyph(
        ctx, x, y, r * 0.96, st.glyph || "star",
        isQuietInactive ? "rgba(140, 154, 180, 0.44)" : effectiveTheme.highlight,
        1.35
      );
    } else if (kind === "notable" || kind === "start" || kind === "mastery") {
      // Ornate double-ring bronze/gold medallion (Notables, Class Starts, Ascendancy Starts)
      const isHero = kind === "start";
      const outerR = r + Math.max(2.6, r * (isHero ? 0.22 : 0.20));

      ctx.beginPath();
      ctx.arc(x, y, outerR, 0, Math.PI * 2);
      ctx.strokeStyle = isQuietInactive ? "rgba(125, 140, 168, 0.26)" : effectiveTheme.ringOuter;
      ctx.lineWidth = isHero ? 1.35 : 1.05;
      ctx.stroke();

      if (r >= 9 && (!isQuietInactive || isHero)) {
        const tickCount = isHero ? 8 : 4;
        ctx.beginPath();
        for (let i = 0; i < tickCount; i++) {
          const a = (i * Math.PI * 2) / tickCount;
          const t0 = r + 1.0;
          const t1 = outerR + (i % 2 === 0 ? 2.4 : 1.2);
          ctx.moveTo(x + Math.cos(a) * t0, y + Math.sin(a) * t0);
          ctx.lineTo(x + Math.cos(a) * t1, y + Math.sin(a) * t1);
        }
        ctx.strokeStyle = strokeCol;
        ctx.lineWidth = 1.05;
        ctx.stroke();
      }

      ctx.beginPath();
      ctx.arc(x, y, r, 0, Math.PI * 2);
      const ng = ctx.createRadialGradient(x, y - r * 0.16, r * 0.08, x, y, r);
      if (isQuietInactive) {
        ng.addColorStop(0, "#171c29");
        ng.addColorStop(1, "#121620");
      } else {
        ng.addColorStop(0, `rgba(${effectiveTheme.auraRgb}, 0.30)`);
        ng.addColorStop(0.55, effectiveTheme.fillInner);
        ng.addColorStop(1, effectiveTheme.fillOuter);
      }
      ctx.fillStyle = ng;
      ctx.fill();
      ctx.strokeStyle = state === "hovered" ? "#fff3d1" : strokeCol;
      ctx.lineWidth = isHero ? 2.4 : (isQuietInactive ? 1.35 : 2.05);
      ctx.stroke();

      // Inner metallic rim highlight
      ctx.beginPath();
      ctx.arc(x, y, r * 0.78, 0, Math.PI * 2);
      ctx.strokeStyle = isQuietInactive
        ? "rgba(125, 140, 168, 0.18)"
        : `rgba(${effectiveTheme.auraRgb}, 0.30)`;
      ctx.lineWidth = 0.85;
      ctx.stroke();

      const glyphColor = isQuietInactive ? "rgba(140, 154, 180, 0.42)" : effectiveTheme.highlight;
      drawInnerGlyph(ctx, x, y, r * 0.92, st.glyph || "star", glyphColor, isHero ? 1.5 : 1.2);
    } else {
      // Small active / power / highlighted passive socket
      ctx.beginPath();
      ctx.arc(x, y, r, 0, Math.PI * 2);
      const sg = ctx.createRadialGradient(x, y - r * 0.15, r * 0.08, x, y, r);
      sg.addColorStop(0, isQuietInactive ? "#171c28" : effectiveTheme.fillInner);
      sg.addColorStop(1, isQuietInactive ? "#121620" : "#0b0e15");
      ctx.fillStyle = sg;
      ctx.fill();
      ctx.strokeStyle = state === "hovered" ? "#fff3d1" : strokeCol;
      ctx.lineWidth = Math.max(1.3, r * 0.24);
      ctx.stroke();

      // Luminous inner core pip
      ctx.beginPath();
      ctx.arc(x, y, Math.max(1.6, r * 0.34), 0, Math.PI * 2);
      ctx.fillStyle = isQuietInactive ? "rgba(140, 154, 180, 0.32)" : effectiveTheme.highlight;
      ctx.fill();

      // Secondary crisp outer ring on PoB2 Royal Amethyst Power Hotspots
      if (hasPower && r >= 5) {
        ctx.beginPath();
        ctx.arc(x, y, r + Math.max(2.2, r * 0.32), 0, Math.PI * 2);
        ctx.strokeStyle = "rgba(167, 139, 250, 0.70)";
        ctx.lineWidth = 1.15;
        ctx.stroke();
      }
    }

    // 4. Optional Node Label below socket
    if (st.label) {
      const lbl = String(st.label);
      ctx.font = `600 11px ${FONT_SANS}`;
      ctx.textAlign = "center";
      ctx.textBaseline = "top";
      ctx.fillStyle = "rgba(7, 9, 13, 0.92)";
      ctx.fillText(lbl, x + 1, y + r + 7);
      ctx.fillStyle = isQuietInactive ? "#8d99ae" : effectiveTheme.label;
      ctx.fillText(lbl, x, y + r + 6);
    }

    ctx.restore();
  }

  // --------------------------------------------------------------------------
  // 4. drawFloatingCallout(ctx, x, y, title, sub, accent, canvasW, canvasH)
  // --------------------------------------------------------------------------
  function drawFloatingCallout(ctx, x, y, title, sub, accent, canvasW, canvasH) {
    if (!ctx || !title) return null;
    const cw = finite(canvasW, ctx.canvas ? ctx.canvas.width : 800);
    const ch = finite(canvasH, ctx.canvas ? ctx.canvas.height : 600);
    const accOpts = (accent && typeof accent === "object") ? accent : { color: accent };
    const accentColor = normalizeAccentColor(accOpts.color);
    const titleStr = String(title || "").trim();
    if (!titleStr) return null;

    const subLines = String(sub || "")
      .split("\n")
      .map(s => s.trim())
      .filter(Boolean);

    ctx.save();
    const titleFont = `600 12.5px ${FONT_SANS}`;
    const subFont = `500 11px ${FONT_MONO}`;

    ctx.font = titleFont;
    const titleW = ctx.measureText(titleStr).width;
    ctx.font = subFont;
    let subW = 0;
    for (let i = 0; i < subLines.length; i++) {
      const mw = ctx.measureText(subLines[i]).width;
      if (mw > subW) subW = mw;
    }

    const padL = 16; // includes space for left accent bar
    const padR = 14;
    const padY = 9;
    const lineGap = subLines.length ? 4 : 0;
    const subLineH = 14.5;
    const boxW = Math.min(Math.max(titleW, subW) + padL + padR, Math.max(160, cw - 28));
    const boxH = padY * 2 + 16 + lineGap + subLines.length * subLineH;

    // Position neatly to right of anchor (x, y), flipping left near right edge, strictly clamped
    let bx = finite(x, cw * 0.5) + 18;
    let by = finite(y, ch * 0.5) - boxH * 0.5;
    if (accOpts.align === "left" || (bx + boxW > cw - 14 && finite(x, 0) - 18 - boxW >= 14)) {
      bx = finite(x, cw * 0.5) - 18 - boxW;
    }
    bx = clamp(bx, 14, Math.max(14, cw - boxW - 14));
    by = clamp(by, 14, Math.max(14, ch - boxH - 14));

    // Subtle leader tick connecting anchor point to card edge when nearby
    if (Number.isFinite(x) && Number.isFinite(y)) {
      const edgeX = bx > x ? bx : (bx + boxW < x ? bx + boxW : clamp(x, bx + 10, bx + boxW - 10));
      const edgeY = clamp(y, by + 10, by + boxH - 10);
      const dist = Math.hypot(edgeX - x, edgeY - y);
      if (dist > 6 && dist < 85) {
        ctx.beginPath();
        ctx.moveTo(x, y);
        ctx.lineTo(edgeX, edgeY);
        ctx.strokeStyle = accentColor;
        ctx.globalAlpha = 0.40;
        ctx.lineWidth = 1.1;
        ctx.stroke();
        ctx.globalAlpha = 1;
      }
    }

    // Soft elevated dark shadow plate (zero heavy shadowBlur overhead)
    roundRectPath(ctx, bx + 2, by + 5, boxW, boxH, 9);
    ctx.fillStyle = "rgba(3, 4, 8, 0.62)";
    ctx.fill();

    // Sleek dark Wraeclast obsidian plate (rgba(12, 15, 22, 0.94))
    roundRectPath(ctx, bx, by, boxW, boxH, 9);
    const cardGrad = ctx.createLinearGradient(bx, by, bx, by + boxH);
    cardGrad.addColorStop(0, "rgba(17, 21, 30, 0.95)");
    cardGrad.addColorStop(1, "rgba(12, 15, 22, 0.94)");
    ctx.fillStyle = cardGrad;
    ctx.fill();

    // Subtle forged antique-brass 1px border
    ctx.strokeStyle = "rgba(200, 158, 79, 0.24)";
    ctx.lineWidth = 1;
    ctx.stroke();

    // Subtle top warm bevel hairline
    ctx.beginPath();
    ctx.moveTo(bx + 10, by + 0.8);
    ctx.lineTo(bx + boxW - 10, by + 0.8);
    ctx.strokeStyle = "rgba(232, 197, 123, 0.14)";
    ctx.lineWidth = 0.8;
    ctx.stroke();

    // Left accent bar (antique gold / sapphire / emerald / royal amethyst)
    roundRectPath(ctx, bx + 4.5, by + 7.5, 3, boxH - 15, 2);
    ctx.fillStyle = accentColor;
    ctx.fill();

    // Crisp Inter Title Line
    ctx.font = titleFont;
    ctx.fillStyle = "#f1ece1";
    ctx.textAlign = "left";
    ctx.textBaseline = "top";
    ctx.fillText(titleStr, bx + padL, by + padY, boxW - padL - padR);

    // Crisp JetBrains Mono Sub-Lines
    if (subLines.length) {
      ctx.font = subFont;
      ctx.fillStyle = "#9ca6ba";
      let sy = by + padY + 16 + lineGap;
      for (let i = 0; i < subLines.length; i++) {
        ctx.fillText(subLines[i], bx + padL, sy, boxW - padL - padR);
        sy += subLineH;
      }
    }

    ctx.restore();
    return { x: bx, y: by, w: boxW, h: boxH };
  }

  // --------------------------------------------------------------------------
  // Public Export: window.OMEN_ASTROLABE
  // --------------------------------------------------------------------------
  window.OMEN_ASTROLABE = {
    drawAstrolabeBackdrop,
    drawConstellationEdge,
    drawConstellationNode,
    drawFloatingCallout
  };
})();
