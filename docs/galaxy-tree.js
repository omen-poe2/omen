/* ==========================================================================
   OMEN — 3D Path of Exile 2 Single-Starter Build Import & Passive Tree Galaxy
   HiDPI 60fps Canvas2D 3D perspective engine featuring:
   - Real Path of Exile 2 1.0 passive icons (64-icon local WebP sprite atlas:
     6 Keystones, 6 Class Starts, 18 Mastery Wheel Medallions replacing all '+',
     24 Sector Notables, Jewel Sockets, +Str/+Dex/+Int & core passive icons)
   - Authentic PoE 2 single-starter build routing: every mock build branches
     exclusively from ONE Class-Start Medallion (never crossing other starts!)
   - Dynamic cinematic camera zoom-out: zooms IN tight on the active Starter
     Node for the Blackhole Import & Lv 1 opening, then smoothly zooms OUT
     as the Pink Target Build and Emerald Level-Up Chaser climb to Keystones
   - Volumetric 3D Celestial Light Beams erupting from Keystones & Notables
   - Zero scroll coupling, pre-baked sprites, Motion: On/Paused support
   ========================================================================== */

(() => {
  'use strict';

  const canvas = document.getElementById('galaxy-tree-canvas');
  if (!canvas) return;
  const ctx = canvas.getContext('2d', { alpha: true });
  if (!ctx) return;

  const prefersReducedMotion = window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  const params = new URLSearchParams(window.location.search);

  /* ------------------------------------------------------------------------
     SEEDED PRNG (Deterministic balanced PoE 2 passive tree geometry)
     ------------------------------------------------------------------------ */
  function createRng(seed) {
    let s = seed >>> 0;
    return () => {
      s = (s + 0x6d2b79f5) >>> 0;
      let t = Math.imul(s ^ (s >>> 15), 1 | s);
      t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
      return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
    };
  }
  const rng = createRng(20260209);

  /* ------------------------------------------------------------------------
     REAL POE 2 1.0 ICON SPRITE ATLAS (8x8 grid of 64x64 icons = 512x512 WebP)
     Indices:
       0..5   : 6 Outer Rim Keystones (Monk, Ranger, Merc, Warrior, Druid, Witch)
       6..11  : 6 Class-Start Medallions
       12..29 : 18 Real Mastery Wheel Center Medallions (zero '+' placeholders!)
       30..53 : 24 Sector-Matched Main-Tree Notable Icons (4 per sector)
       54     : Abyss Jewel Socket
       55..58 : +Str, +Dex, +Int, +All Attributes
       59..63 : Life, Mana, Energy Shield, Elemental Damage, Attack Damage
     ------------------------------------------------------------------------ */
  const iconAtlas = new Image();
  let iconAtlasReady = false;
  iconAtlas.onload = () => {
    iconAtlasReady = true;
    if (typeof renderFrame === 'function' && (isPaused || rafId === null)) {
      renderFrame(0);
    }
  };
  iconAtlas.src = 'assets/poe2-tree-icons.webp';

  function drawAtlasIcon(iconIdx, cx, cy, drawSize, alpha) {
    if (!iconAtlasReady || iconIdx < 0 || iconIdx > 63 || drawSize < 3) return;
    const col = iconIdx % 8;
    const row = Math.floor(iconIdx / 8);
    ctx.save();
    ctx.globalAlpha = alpha;
    ctx.drawImage(
      iconAtlas,
      col * 64,
      row * 64,
      64,
      64,
      cx - drawSize * 0.5,
      cy - drawSize * 0.5,
      drawSize,
      drawSize
    );
    ctx.restore();
  }

  /* ------------------------------------------------------------------------
     RICH POE 2 MULTI-COLOR PALETTES
     ------------------------------------------------------------------------ */
  const PALETTES = {
    pink: {
      core: '#FFEBF7',
      bright: '#FF86D4',
      mid: '#EC4899',
      rgb: '246, 98, 188',
      glowKey: 'pink',
      beamKey: 'beamPink'
    },
    green: {
      core: '#E8FFF6',
      bright: '#62F0B2',
      mid: '#10B981',
      rgb: '58, 228, 156',
      glowKey: 'green',
      beamKey: 'beamGreen'
    },
    gold: {
      core: '#FFF6D8',
      bright: '#F7D88E',
      mid: '#D4A857',
      rgb: '242, 204, 124',
      glowKey: 'gold',
      beamKey: 'beamGold'
    },
    cyan: {
      core: '#E6FCFF',
      bright: '#84EAFF',
      mid: '#38BDF8',
      rgb: '96, 218, 250',
      glowKey: 'cyan',
      beamKey: 'beamCyan'
    },
    violet: {
      core: '#F8E8FF',
      bright: '#DF9CFF',
      mid: '#A855F7',
      rgb: '198, 124, 250',
      glowKey: 'violet',
      beamKey: 'beamViolet'
    },
    crimson: {
      core: '#FFECE8',
      bright: '#FF8B80',
      mid: '#EF4444',
      rgb: '248, 114, 106',
      glowKey: 'crimson',
      beamKey: 'beamCrimson'
    },
    amber: {
      core: '#FFF3DF',
      bright: '#FFC070',
      mid: '#F59E0B',
      rgb: '252, 182, 86',
      glowKey: 'amber',
      beamKey: 'beamGold'
    }
  };

  /* ------------------------------------------------------------------------
     PRE-BAKED OFFSCREEN SPRITES (Radial glows, nebulas, volumetric light beams)
     ------------------------------------------------------------------------ */
  function makeRadialSprite(size, stops) {
    const off = document.createElement('canvas');
    off.width = size;
    off.height = size;
    const octx = off.getContext('2d');
    const half = size / 2;
    const g = octx.createRadialGradient(half, half, 0, half, half, half);
    stops.forEach(([offset, color]) => g.addColorStop(offset, color));
    octx.fillStyle = g;
    octx.fillRect(0, 0, size, size);
    return off;
  }

  function makeBeamSprite(rgb, coreRgb = '255, 255, 255') {
    const w = 128;
    const h = 420;
    const off = document.createElement('canvas');
    off.width = w;
    off.height = h;
    const octx = off.getContext('2d');
    const cx = w / 2;

    const outerSteps = [
      { halfW: 48, topW: 60, aBot: 0.24, aMid: 0.11 },
      { halfW: 24, topW: 32, aBot: 0.42, aMid: 0.22 },
      { halfW: 11, topW: 15, aBot: 0.72, aMid: 0.40 },
      { halfW: 4.5, topW: 6.0, aBot: 0.92, aMid: 0.56 }
    ];

    outerSteps.forEach((st) => {
      const vg = octx.createLinearGradient(cx, h, cx, 0);
      vg.addColorStop(0.0, `rgba(${rgb}, 0.0)`);
      vg.addColorStop(0.04, `rgba(${rgb}, ${st.aBot})`);
      vg.addColorStop(0.32, `rgba(${rgb}, ${st.aMid})`);
      vg.addColorStop(0.75, `rgba(${rgb}, ${(st.aMid * 0.26).toFixed(3)})`);
      vg.addColorStop(1.0, `rgba(${rgb}, 0.0)`);

      octx.beginPath();
      octx.moveTo(cx - st.halfW, h);
      octx.lineTo(cx - st.topW, 0);
      octx.lineTo(cx + st.topW, 0);
      octx.lineTo(cx + st.halfW, h);
      octx.closePath();
      octx.fillStyle = vg;
      octx.fill();
    });

    const coreV = octx.createLinearGradient(cx, h, cx, h * 0.06);
    coreV.addColorStop(0.0, `rgba(${coreRgb}, 0.0)`);
    coreV.addColorStop(0.04, `rgba(${coreRgb}, 1.0)`);
    coreV.addColorStop(0.38, `rgba(${coreRgb}, 0.68)`);
    coreV.addColorStop(0.78, `rgba(${coreRgb}, 0.16)`);
    coreV.addColorStop(1.0, `rgba(${coreRgb}, 0.0)`);
    octx.fillStyle = coreV;
    octx.fillRect(cx - 2.2, h * 0.06, 4.4, h * 0.94);

    const baseG = octx.createRadialGradient(cx, h - 14, 0, cx, h - 14, 46);
    baseG.addColorStop(0.0, `rgba(${coreRgb}, 1.0)`);
    baseG.addColorStop(0.28, `rgba(${rgb}, 0.72)`);
    baseG.addColorStop(0.68, `rgba(${rgb}, 0.22)`);
    baseG.addColorStop(1.0, `rgba(${rgb}, 0.0)`);
    octx.fillStyle = baseG;
    octx.beginPath();
    octx.arc(cx, h - 14, 46, 0, Math.PI * 2);
    octx.fill();

    return off;
  }

  const SPRITES = {
    pink: makeRadialSprite(96, [
      [0.0, 'rgba(255, 236, 248, 0.98)'],
      [0.18, 'rgba(255, 118, 206, 0.72)'],
      [0.46, 'rgba(236, 72, 153, 0.28)'],
      [0.76, 'rgba(190, 36, 120, 0.08)'],
      [1.0, 'rgba(190, 36, 120, 0.0)']
    ]),
    green: makeRadialSprite(96, [
      [0.0, 'rgba(232, 255, 246, 0.98)'],
      [0.18, 'rgba(84, 242, 174, 0.72)'],
      [0.46, 'rgba(16, 185, 129, 0.28)'],
      [0.76, 'rgba(12, 130, 92, 0.08)'],
      [1.0, 'rgba(12, 130, 92, 0.0)']
    ]),
    gold: makeRadialSprite(96, [
      [0.0, 'rgba(255, 248, 222, 0.98)'],
      [0.18, 'rgba(246, 212, 136, 0.68)'],
      [0.45, 'rgba(212, 168, 87, 0.25)'],
      [0.75, 'rgba(176, 132, 64, 0.07)'],
      [1.0, 'rgba(176, 132, 64, 0.0)']
    ]),
    cyan: makeRadialSprite(96, [
      [0.0, 'rgba(235, 252, 255, 0.98)'],
      [0.18, 'rgba(122, 230, 255, 0.68)'],
      [0.45, 'rgba(56, 189, 248, 0.25)'],
      [0.75, 'rgba(34, 130, 186, 0.07)'],
      [1.0, 'rgba(34, 130, 186, 0.0)']
    ]),
    violet: makeRadialSprite(96, [
      [0.0, 'rgba(250, 232, 255, 0.98)'],
      [0.18, 'rgba(216, 146, 255, 0.68)'],
      [0.45, 'rgba(168, 85, 247, 0.25)'],
      [0.75, 'rgba(116, 56, 188, 0.07)'],
      [1.0, 'rgba(116, 56, 188, 0.0)']
    ]),
    crimson: makeRadialSprite(96, [
      [0.0, 'rgba(255, 236, 232, 0.98)'],
      [0.18, 'rgba(255, 132, 120, 0.68)'],
      [0.45, 'rgba(239, 68, 68, 0.25)'],
      [0.75, 'rgba(172, 42, 42, 0.07)'],
      [1.0, 'rgba(172, 42, 42, 0.0)']
    ]),
    amber: makeRadialSprite(96, [
      [0.0, 'rgba(255, 244, 224, 0.98)'],
      [0.18, 'rgba(255, 192, 108, 0.68)'],
      [0.45, 'rgba(245, 158, 11, 0.25)'],
      [0.75, 'rgba(182, 108, 12, 0.07)'],
      [1.0, 'rgba(182, 108, 12, 0.0)']
    ]),
    nebulaPink: makeRadialSprite(256, [
      [0.0, 'rgba(246, 86, 184, 0.34)'],
      [0.26, 'rgba(208, 52, 148, 0.16)'],
      [0.58, 'rgba(122, 28, 92, 0.055)'],
      [1.0, 'rgba(6, 7, 11, 0.0)']
    ]),
    nebulaGreen: makeRadialSprite(256, [
      [0.0, 'rgba(52, 224, 152, 0.28)'],
      [0.28, 'rgba(18, 158, 106, 0.13)'],
      [0.60, 'rgba(10, 82, 58, 0.045)'],
      [1.0, 'rgba(6, 7, 11, 0.0)']
    ]),
    nebulaGold: makeRadialSprite(256, [
      [0.0, 'rgba(242, 206, 134, 0.32)'],
      [0.26, 'rgba(196, 148, 78, 0.15)'],
      [0.58, 'rgba(116, 82, 40, 0.05)'],
      [1.0, 'rgba(6, 7, 11, 0.0)']
    ]),
    nebulaCyan: makeRadialSprite(256, [
      [0.0, 'rgba(98, 212, 248, 0.26)'],
      [0.28, 'rgba(56, 148, 198, 0.12)'],
      [0.62, 'rgba(28, 72, 112, 0.045)'],
      [1.0, 'rgba(6, 7, 11, 0.0)']
    ]),
    nebulaViolet: makeRadialSprite(256, [
      [0.0, 'rgba(192, 112, 248, 0.26)'],
      [0.30, 'rgba(132, 66, 198, 0.12)'],
      [0.64, 'rgba(62, 30, 108, 0.04)'],
      [1.0, 'rgba(6, 7, 11, 0.0)']
    ]),
    beamPink: makeBeamSprite('246, 98, 188', '255, 236, 248'),
    beamGreen: makeBeamSprite('58, 228, 156', '234, 255, 246'),
    beamGold: makeBeamSprite('244, 206, 126', '255, 249, 228'),
    beamCyan: makeBeamSprite('96, 218, 250', '236, 252, 255'),
    beamViolet: makeBeamSprite('198, 124, 250', '248, 234, 255'),
    beamCrimson: makeBeamSprite('248, 114, 106', '255, 238, 234')
  };

  /* ------------------------------------------------------------------------
     AUTHENTIC POE 2 6-SECTOR PASSIVE SKILL TREE TOPOLOGY (~301 NODES)
     Every Keystone, Class Start, Mastery Wheel, Notable, Jewel & Small Node
     carries its real PoE 2 1.0 icon index from poe2-tree-icons.webp!
     ------------------------------------------------------------------------ */
  const MAX_TREE_R = 640;
  const SPIRAL_TWIST = 0.27;

  function spiralCoord(r, baseAngle, localAngle = 0, zBump = 0) {
    const rNorm = r / MAX_TREE_R;
    const theta = baseAngle + SPIRAL_TWIST * Math.pow(rNorm, 1.28) + localAngle;
    const x = Math.cos(theta) * r;
    const y = Math.sin(theta) * r;
    const dish = -Math.pow(rNorm, 1.85) * 56;
    const wave =
      Math.sin(theta * 3 - r * 0.0085) * 18 +
      Math.cos(theta * 2 + r * 0.011) * 12;
    return { x, y, z: dish + wave + zBump, theta };
  }

  // Real sector-matched small travel & attribute icons per class sector
  const SECTOR_SMALL_ICONS = [
    [56, 57, 61, 62], // 0: Monk (Dex, Int, ES, Ele)
    [56, 63, 59, 62], // 1: Ranger (Dex, Damage, Life, Ele)
    [55, 56, 63, 59], // 2: Mercenary (Str, Dex, Damage, Life)
    [55, 59, 63, 55], // 3: Warrior (Str, Life, Damage, Str)
    [55, 57, 59, 60], // 4: Druid/Templar (Str, Int, Life, Mana)
    [57, 60, 61, 62]  // 5: Witch/Sorceress (Int, Mana, ES, Ele)
  ];

  // Real Mastery Wheel icons mapped to each of the 18 circular Notable Wheels (6 inner, 6 mid, 6 outer)
  const WHEEL_MASTERY_ICONS = [
    // Inner 6 wheels (sectors 0..5)
    12, 13, 14, 15, 16, 17,
    // Mid 6 wheels (sectors 0..5)
    18, 19, 20, 21, 22, 23,
    // Outer 6 wheels (sectors 0..5)
    24, 25, 26, 27, 28, 29
  ];

  function buildPassiveGalaxy() {
    const nodes = [];
    const edges = [];
    const wheels = [];
    const adj = new Map();

    // 0: Monk (Cyan), 1: Ranger (Green), 2: Mercenary (Gold),
    // 3: Warrior (Crimson), 4: Druid/Templar (Amber), 5: Witch/Sorceress (Violet)
    const ARM_PALETTE = ['cyan', 'green', 'gold', 'crimson', 'amber', 'violet'];
    const ARM_NOTABLE_ACCENT = ['pink', 'cyan', 'amber', 'gold', 'pink', 'pink'];
    const ARM_KEYSTONE_PALETTE = ['pink', 'cyan', 'gold', 'crimson', 'violet', 'pink'];
    const ARM_BASE_ANGLES = Array.from({ length: 6 }, (_, i) => i * (Math.PI / 3) - Math.PI / 6);

    let smallCounter = 0;

    function addNode(x, y, z, type, arm, palette, wheelId = -1, iconIdx = -1) {
      const id = nodes.length;
      const r = Math.hypot(x, y);
      let resolvedIcon = iconIdx;
      if (resolvedIcon < 0) {
        if (type === 'core') resolvedIcon = 58; // +All Attribute Origin Crest
        else if (type === 'socket') resolvedIcon = 54; // Abyss Jewel Socket
        else {
          const pool = SECTOR_SMALL_ICONS[Math.max(0, arm % 6)];
          resolvedIcon = pool[smallCounter++ % pool.length];
        }
      }

      nodes.push({
        id,
        x,
        y,
        z,
        r,
        rNorm: Math.min(1.25, r / MAX_TREE_R),
        type, // 'core' | 'start' | 'highway' | 'small' | 'notable' | 'socket' | 'keystone'
        arm,
        palette,
        wheelId,
        iconIdx: resolvedIcon,
        inPlan: false,
        planOrder: -1,
        pinkLevel: 0.0,
        allocLevel: 0.0,
        allocColor: 'green',
        hitFlash: 0.0,
        hitPalette: 'pink',
        beamEnergy: 0.0,
        beamPalette: 'pink',
        beamPersistent: 0.0,
        hover: 0,
        phase: rng() * Math.PI * 2,
        sx: 0,
        sy: 0,
        sz: 0,
        persp: 1
      });
      adj.set(id, []);
      return id;
    }

    function addEdge(a, b, kind, palette) {
      const idx = edges.length;
      const na = nodes[a];
      const nb = nodes[b];
      const outward = nb.r >= na.r;
      edges.push({
        id: idx,
        a,
        b,
        kind,
        palette,
        inPlan: false,
        pinkLevel: 0.0,
        allocLevel: 0.0,
        allocColor: 'green',
        hitFlash: 0.0,
        hitPalette: 'pink'
      });
      adj.get(a).push({ edgeIdx: idx, to: b, outward });
      adj.get(b).push({ edgeIdx: idx, to: a, outward: !outward });
      return idx;
    }

    // 1. CENTRAL ASCENDANCY HUB + 6 REAL CLASS-START MEDALLIONS (icons 6..11)
    const coreId = addNode(0, 0, 14, 'core', -1, 'gold', -1, 58);
    const startIds = [];
    for (let arm = 0; arm < 6; arm++) {
      const p = spiralCoord(96, ARM_BASE_ANGLES[arm], 0, 10);
      const pal = ARM_PALETTE[arm];
      const sid = addNode(p.x, p.y, p.z, 'start', arm, pal, -1, 6 + arm);
      startIds.push(sid);
      // Decorative hub spoke (never traversed by single-starter builds!)
      addEdge(coreId, sid, 'core', pal);
    }

    // Inner starter-ring bridge nodes between adjacent class starts (authentic PoE 2 travel highway!)
    for (let arm = 0; arm < 6; arm++) {
      const next = (arm + 1) % 6;
      const a0 = ARM_BASE_ANGLES[arm];
      const a1 = a0 + Math.PI / 3;
      const pMid = spiralCoord(112, (a0 + a1) * 0.5, 0, 4);
      const midId = addNode(pMid.x, pMid.y, pMid.z, 'small', arm, ARM_PALETTE[arm]);
      addEdge(startIds[arm], midId, 'ring', ARM_PALETTE[arm]);
      addEdge(midId, startIds[next], 'ring', ARM_PALETTE[next]);
    }

    // 2. SIX RADIATING SPIRAL HIGHWAY SPINES (6 x 7 = 42 nodes)
    const spineRadii = [156, 218, 280, 346, 414, 486, 556];
    const spines = [];

    for (let arm = 0; arm < 6; arm++) {
      const pal = ARM_PALETTE[arm];
      const armList = [];
      let prevId = startIds[arm];

      for (let step = 0; step < spineRadii.length; step++) {
        const r = spineRadii[step];
        const wobble = (step % 2 === 0 ? 1 : -1) * 0.022;
        const p = spiralCoord(r, ARM_BASE_ANGLES[arm], wobble, step === 1 || step === 4 ? 5 : 0);
        const nType = step === 1 || step === 4 ? 'highway' : 'small';
        const nid = addNode(p.x, p.y, p.z, nType, arm, pal);
        armList.push(nid);
        addEdge(prevId, nid, 'highway', pal);
        prevId = nid;
      }
      spines.push(armList);
    }

    // 3. TWO CONCENTRIC INTER-ARM TRAVEL RINGS (r = 218 & r = 414)
    const innerRingMidIds = [];
    const outerRingMidIds = [];

    function buildInterArmArc(armA, armB, nodeA, nodeB, radius, isOuter) {
      const a0 = ARM_BASE_ANGLES[armA];
      const a1 = a0 + Math.PI / 3;
      const pal = ARM_PALETTE[armA];
      let prev = nodeA;
      let midId = null;

      for (let i = 1; i <= 3; i++) {
        const t = i / 4;
        const angle = a0 + (a1 - a0) * t;
        const rArc = radius + Math.sin(t * Math.PI) * (isOuter ? 10 : 6);
        const p = spiralCoord(rArc, angle, 0, isOuter ? -2 : 2);
        const nid = addNode(p.x, p.y, p.z, 'small', armA, pal);
        addEdge(prev, nid, 'ring', pal);
        if (i === 2) midId = nid;
        prev = nid;
      }
      addEdge(prev, nodeB, 'ring', ARM_PALETTE[armB]);
      return midId;
    }

    for (let arm = 0; arm < 6; arm++) {
      const next = (arm + 1) % 6;
      innerRingMidIds.push(buildInterArmArc(arm, next, spines[arm][1], spines[next][1], 218, false));
      outerRingMidIds.push(buildInterArmArc(arm, next, spines[arm][4], spines[next][4], 414, true));
    }

    // 4. 18 CIRCULAR NOTABLE WHEELS WITH REAL POE 2 1.0 MASTERY EMBLEMS & NOTABLE ICONS
    const sectorNotableCursor = [0, 0, 0, 0, 0, 0];
    function nextSectorNotableIcon(arm) {
      const idx = 30 + arm * 4 + (sectorNotableCursor[arm] % 4);
      sectorNotableCursor[arm] += 1;
      return idx;
    }

    function addNotableWheel(opts) {
      const {
        anchorId,
        centerR,
        centerAngle,
        wheelR,
        perSide,
        outwardDir,
        arm,
        palette,
        notablePalette = palette
      } = opts;

      const wheelId = wheels.length;
      const centerP = spiralCoord(centerR, centerAngle, 0, 4);
      const radialDir = Math.atan2(centerP.y, centerP.x);
      const entryAngle = radialDir + (outwardDir > 0 ? Math.PI : 0);
      const apexAngle = radialDir + (outwardDir > 0 ? 0 : Math.PI);

      wheels.push({
        x: centerP.x,
        y: centerP.y,
        z: centerP.z,
        radius: wheelR * 0.56,
        palette: notablePalette,
        masteryIconIdx: WHEEL_MASTERY_ICONS[wheelId % WHEEL_MASTERY_ICONS.length],
        anchorId,
        notableId: -1
      });
      const wheelRecord = wheels[wheelId];

      const ex = centerP.x + Math.cos(entryAngle) * wheelR;
      const ey = centerP.y + Math.sin(entryAngle) * wheelR;
      const entryId = addNode(ex, ey, centerP.z + 2, 'small', arm, palette, wheelId);
      addEdge(anchorId, entryId, 'wheel', palette);

      const nx = centerP.x + Math.cos(apexAngle) * (wheelR * 1.08);
      const ny = centerP.y + Math.sin(apexAngle) * (wheelR * 1.08);
      const notableIcon = nextSectorNotableIcon(arm);
      const notableId = addNode(nx, ny, centerP.z + 8, 'notable', arm, notablePalette, wheelId, notableIcon);
      wheelRecord.notableId = notableId;

      for (const side of [-1, 1]) {
        let prev = entryId;
        for (let step = 1; step <= perSide; step++) {
          const frac = step / (perSide + 1);
          const a = entryAngle + side * frac * Math.PI;
          const sx = centerP.x + Math.cos(a) * wheelR;
          const sy = centerP.y + Math.sin(a) * wheelR;
          const sz = centerP.z + 3 + Math.sin(frac * Math.PI) * 3;
          const nodePal = step === perSide ? notablePalette : palette;
          const sid = addNode(sx, sy, sz, 'small', arm, nodePal, wheelId);
          addEdge(prev, sid, 'wheel', nodePal);
          prev = sid;
        }
        addEdge(prev, notableId, 'wheel', notablePalette);
      }

      return notableId;
    }

    // 4a. 6 Inner Notable Wheels
    for (let arm = 0; arm < 6; arm++) {
      addNotableWheel({
        anchorId: innerRingMidIds[arm],
        centerR: 164,
        centerAngle: ARM_BASE_ANGLES[arm] + Math.PI / 6,
        wheelR: 28,
        perSide: 2,
        outwardDir: -1,
        arm,
        palette: ARM_PALETTE[arm],
        notablePalette: arm % 2 === 0 ? 'pink' : ARM_NOTABLE_ACCENT[arm]
      });
    }

    // 4b. 6 Mid-Ring Major Notable Wheels
    for (let arm = 0; arm < 6; arm++) {
      addNotableWheel({
        anchorId: innerRingMidIds[arm],
        centerR: 314,
        centerAngle: ARM_BASE_ANGLES[arm] + Math.PI / 6,
        wheelR: 42,
        perSide: 3,
        outwardDir: 1,
        arm,
        palette: ARM_PALETTE[arm],
        notablePalette: ARM_NOTABLE_ACCENT[arm]
      });
    }

    // 4c. 6 Outer Rim Grand Notable Wheels
    for (let arm = 0; arm < 6; arm++) {
      addNotableWheel({
        anchorId: outerRingMidIds[arm],
        centerR: 498,
        centerAngle: ARM_BASE_ANGLES[arm] + Math.PI / 6,
        wheelR: 48,
        perSide: 3,
        outwardDir: 1,
        arm,
        palette: ARM_PALETTE[arm],
        notablePalette: arm === 0 || arm === 3 || arm === 5 ? 'pink' : ARM_NOTABLE_ACCENT[arm]
      });
    }

    // 4d. 6 Mid-Outer Highway Side Notable Arcs
    for (let arm = 0; arm < 6; arm++) {
      const pal = ARM_PALETTE[arm];
      const sideSign = arm % 2 === 0 ? 1 : -1;
      let prev = spines[arm][3];
      for (let s = 1; s <= 4; s++) {
        const r = 346 + s * 22;
        const aOff = sideSign * (0.08 + s * 0.048);
        const p = spiralCoord(r, ARM_BASE_ANGLES[arm], aOff, s === 4 ? 6 : 1);
        const isEnd = s === 4;
        const nPal = isEnd ? ARM_NOTABLE_ACCENT[arm] : pal;
        const icon = isEnd ? nextSectorNotableIcon(arm) : -1;
        const nid = addNode(p.x, p.y, p.z, isEnd ? 'notable' : 'small', arm, nPal, -1, icon);
        addEdge(prev, nid, 'wheel', nPal);
        prev = nid;
      }
    }

    // 5. SIX DIAMOND JEWEL SOCKETS (real AbyssJewelNode icon #54!)
    for (let arm = 0; arm < 6; arm++) {
      const pal = arm % 2 === 0 ? 'pink' : 'cyan';
      const useOuter = arm % 2 === 1;
      const anchor = spines[arm][useOuter ? 4 : 2];
      const rStub = useOuter ? 446 : 294;
      const rSock = useOuter ? 476 : 318;
      const sideOff = useOuter ? -0.105 : 0.115;

      const pStub = spiralCoord(rStub, ARM_BASE_ANGLES[arm], sideOff * 0.55, 3);
      const stubId = addNode(pStub.x, pStub.y, pStub.z, 'small', arm, ARM_PALETTE[arm]);
      addEdge(anchor, stubId, 'socket', ARM_PALETTE[arm]);

      const pSock = spiralCoord(rSock, ARM_BASE_ANGLES[arm], sideOff, 9);
      const sockId = addNode(pSock.x, pSock.y, pSock.z, 'socket', arm, pal, -1, 54);
      addEdge(stubId, sockId, 'socket', pal);
    }

    // 6. SIX ORNATE OUTER RIM KEYSTONES (real PoE 2 1.0 Keystone icons 0..5!)
    const keystoneIds = [];
    for (let arm = 0; arm < 6; arm++) {
      const pal = ARM_KEYSTONE_PALETTE[arm];
      const anchor = spines[arm][6];
      const flare = (arm % 2 === 0 ? 1 : -1) * 0.065;

      const pBridge = spiralCoord(592, ARM_BASE_ANGLES[arm], flare * 0.5, 6);
      const bridgeId = addNode(pBridge.x, pBridge.y, pBridge.z, 'small', arm, pal);
      addEdge(anchor, bridgeId, 'keystone', pal);

      const pKey = spiralCoord(624, ARM_BASE_ANGLES[arm], flare, 14);
      const keyId = addNode(pKey.x, pKey.y, pKey.z, 'keystone', arm, pal, -1, arm);
      addEdge(bridgeId, keyId, 'keystone', pal);
      keystoneIds.push(keyId);
    }

    // 7. SIX COSMIC GALACTIC FRONTIER FILAMENTS
    for (let arm = 0; arm < 6; arm++) {
      const pal = ARM_PALETTE[arm];
      let prev = spines[arm][5];
      const tailSign = arm % 2 === 0 ? -1 : 1;
      for (let s = 1; s <= 6; s++) {
        const r = 534 + s * 42;
        const aOff = tailSign * (0.11 + s * 0.058);
        const p = spiralCoord(r, ARM_BASE_ANGLES[arm], aOff, -s * 5);
        const nid = addNode(p.x, p.y, p.z, 'small', arm, pal);
        addEdge(prev, nid, 'frontier', pal);
        prev = nid;
      }
    }

    return { nodes, edges, wheels, adj, coreId, startIds, keystoneIds };
  }

  const TREE = buildPassiveGalaxy();

  /* ------------------------------------------------------------------------
     340 3D STARS + 260 MULTI-COLOR GALAXY DUST + 82 BLACKHOLE ACCRETION STREAMS
     ------------------------------------------------------------------------ */
  const STAR_COUNT = 340;
  const stars = Array.from({ length: STAR_COUNT }, () => {
    const angle = rng() * Math.PI * 2;
    const radius = 50 + Math.pow(rng(), 0.72) * 1240;
    const z = (rng() - 0.5) * 920;
    const tintRoll = rng();
    const color =
      tintRoll < 0.34
        ? '246, 240, 232'
        : tintRoll < 0.56
          ? '246, 118, 198'
          : tintRoll < 0.74
            ? '242, 206, 138'
            : tintRoll < 0.88
              ? '122, 224, 255'
              : '92, 236, 174';
    return {
      angle,
      radius,
      z,
      speed: 8 + rng() * 18,
      size: 0.65 + Math.pow(rng(), 2.0) * 2.2,
      alpha: 0.30 + rng() * 0.68,
      twinkleSpeed: 1.0 + rng() * 2.6,
      phase: rng() * Math.PI * 2,
      heroGlint: rng() < 0.12,
      color
    };
  });

  const DUST_COUNT = 260;
  const ARM_DUST_COLORS = [
    '108, 222, 252',
    '72, 232, 166',
    '244, 208, 134',
    '248, 118, 112',
    '248, 108, 194',
    '204, 130, 252'
  ];
  const spiralDust = Array.from({ length: DUST_COUNT }, (_, idx) => {
    const arm = idx % 6;
    const baseAngle = arm * (Math.PI / 3) - Math.PI / 6;
    const radius = 75 + Math.pow(rng(), 0.82) * 690;
    const spread = (rng() - 0.5) * (0.28 + (radius / 750) * 0.38);
    const zOff = (rng() - 0.5) * 68;
    return {
      arm,
      baseAngle,
      radius,
      spread,
      zOff,
      speed: 6 + rng() * 13,
      size: 0.75 + rng() * 1.45,
      alpha: 0.22 + rng() * 0.52,
      phase: rng() * Math.PI * 2,
      color: ARM_DUST_COLORS[arm]
    };
  });

  const ACCRETION_COUNT = 82;
  const ACCRETION_COLORS = [
    '255, 104, 198',
    '255, 162, 224',
    '246, 208, 134',
    '118, 226, 255',
    '204, 128, 252',
    '76, 238, 172'
  ];
  const accretionStreams = Array.from({ length: ACCRETION_COUNT }, (_, i) => ({
    angle: (i / ACCRETION_COUNT) * Math.PI * 2 + rng() * 0.4,
    radius: 32 + rng() * 260,
    zOff: (rng() - 0.5) * 28,
    speed: 2.1 + rng() * 2.8,
    infall: 110 + rng() * 175,
    arcLen: 0.18 + rng() * 0.36,
    width: 0.9 + rng() * 1.8,
    color: ACCRETION_COLORS[i % ACCRETION_COLORS.length],
    phase: rng() * Math.PI * 2
  }));

  const beamSparks = [];
  const collapseWisps = [];

  /* ------------------------------------------------------------------------
     AUTHENTIC SINGLE-STARTER POE 2 BUILD ARCHETYPES (6 Classes!)
     Every build branches strictly from ONE single Starter Medallion and
     expands naturally across its home sector + 1-2 adjacent wings!
     ------------------------------------------------------------------------ */
  const BUILD_ARCHETYPES = [
    { name: 'Stormweaver Archmage', startArm: 5, favoredArms: [5, 4, 0], wepSet1Arm: 0, wepSet2Arm: 4 },
    { name: 'Gemling Overdrive', startArm: 2, favoredArms: [2, 3, 1], wepSet1Arm: 1, wepSet2Arm: 3 },
    { name: 'Invoker Tempest', startArm: 0, favoredArms: [0, 5, 1], wepSet1Arm: 1, wepSet2Arm: 5 },
    { name: 'Titan Earthquake', startArm: 3, favoredArms: [3, 2, 4], wepSet1Arm: 2, wepSet2Arm: 4 },
    { name: 'Shaman Primalist', startArm: 4, favoredArms: [4, 5, 3], wepSet1Arm: 5, wepSet2Arm: 3 },
    { name: 'Deadeye Tailwind', startArm: 1, favoredArms: [1, 0, 2], wepSet1Arm: 0, wepSet2Arm: 2 }
  ];

  let buildCycle = 0;
  let currentArchetype = BUILD_ARCHETYPES[0];
  let activeStartId = TREE.startIds[currentArchetype.startArm];
  let planEdges = [];
  let planNodeIds = [];
  let planCentroid = { x: 0, y: 0 };
  let pinkCompletedCount = 0;
  let greenCompletedCount = 0;

  function generateSingleStarterBlueprint(cycleIdx) {
    currentArchetype = BUILD_ARCHETYPES[cycleIdx % BUILD_ARCHETYPES.length];
    activeStartId = TREE.startIds[currentArchetype.startArm];
    const startNode = TREE.nodes[activeStartId];
    const favoredArms = new Set(currentArchetype.favoredArms);
    const TARGET_NODES = 104;

    // Reset tree illumination state
    for (let i = 0; i < TREE.nodes.length; i++) {
      const n = TREE.nodes[i];
      n.inPlan = false;
      n.planOrder = -1;
      n.pinkLevel = 0;
      n.allocLevel = 0;
      n.allocColor = 'green';
      n.beamEnergy = 0;
      n.beamPersistent = 0;
      n.hitFlash = 0;
    }
    for (let i = 0; i < TREE.edges.length; i++) {
      const e = TREE.edges[i];
      e.inPlan = false;
      e.pinkLevel = 0;
      e.allocLevel = 0;
      e.allocColor = 'green';
      e.hitFlash = 0;
    }

    // Authentic PoE 2 graph rule: NEVER traverse through the central hub OR any other class's Starter Node!
    const blockedNodes = new Set([TREE.coreId]);
    for (let i = 0; i < TREE.startIds.length; i++) {
      if (TREE.startIds[i] !== activeStartId) {
        blockedNodes.add(TREE.startIds[i]);
      }
    }

    const visited = new Set([activeStartId]);
    const plannedEdges = [];
    const plannedNodes = [activeStartId];
    startNode.inPlan = true;
    startNode.planOrder = 0;
    startNode.allocColor = 'green';

    const bRng = createRng(742913 + cycleIdx * 9137);
    const pool = [];

    function enqueueNeighbors(fromId) {
      const fromNode = TREE.nodes[fromId];
      const links = TREE.adj.get(fromId) || [];
      for (let i = 0; i < links.length; i++) {
        const lk = links[i];
        const dest = TREE.nodes[lk.to];
        const edge = TREE.edges[lk.edgeIdx];
        if (visited.has(dest.id) || blockedNodes.has(dest.id) || edge.kind === 'core') continue;

        let score = bRng() * 2.8;
        const isHomeArm = dest.arm === currentArchetype.startArm;
        const isFavored = favoredArms.has(dest.arm);

        if (isHomeArm) score += 18.0;
        else if (isFavored) score += 11.5;
        else score -= 12.0;

        if (dest.type === 'keystone') score += isFavored ? 19.0 : -4.0;
        else if (dest.type === 'notable') score += isFavored ? 14.5 : -2.0;
        else if (dest.type === 'socket') score += isFavored ? 13.0 : -2.0;
        else if (dest.type === 'highway') score += isFavored ? 10.5 : -4.0;

        if (edge.kind === 'highway') score += 8.0;
        if (edge.kind === 'wheel') score += fromNode.wheelId >= 0 ? 11.0 : 7.5;
        if (edge.kind === 'keystone') score += 9.5;
        if (edge.kind === 'ring') score += 5.0;
        if (edge.kind === 'frontier') score -= 3.5;

        // Grow smoothly outward from the single Starter Node!
        const distFromStart = Math.hypot(dest.x - startNode.x, dest.y - startNode.y);
        score -= (distFromStart / 640) * 5.2;

        pool.push({ from: fromId, to: dest.id, edgeIdx: lk.edgeIdx, score });
      }
    }

    enqueueNeighbors(activeStartId);

    let sumX = startNode.x;
    let sumY = startNode.y;

    while (plannedNodes.length < TARGET_NODES && pool.length > 0) {
      pool.sort((a, b) => b.score - a.score);
      const pickMax = Math.min(3, pool.length);
      const pickIdx = bRng() < 0.74 ? 0 : Math.floor(bRng() * pickMax);
      const cand = pool.splice(pickIdx, 1)[0];
      if (visited.has(cand.to)) continue;

      visited.add(cand.to);
      const destNode = TREE.nodes[cand.to];
      const edge = TREE.edges[cand.edgeIdx];
      destNode.inPlan = true;
      destNode.planOrder = plannedNodes.length;
      edge.inPlan = true;

      // Rich multi-color PoE 2 allocation roles:
      // Core path = vibrant Emerald Green; Weapon Set I wing = Ice Cyan;
      // Weapon Set II wing = Amethyst Violet; Keystones = sector/gold/crimson!
      let branchColor = 'green';
      if (destNode.type === 'keystone') {
        branchColor = destNode.palette === 'pink' ? 'gold' : destNode.palette;
      } else if (destNode.type === 'socket') {
        branchColor = 'cyan';
      } else if (destNode.arm === currentArchetype.wepSet1Arm && destNode.rNorm > 0.44) {
        branchColor = 'cyan';
      } else if (destNode.arm === currentArchetype.wepSet2Arm && destNode.rNorm > 0.44) {
        branchColor = 'violet';
      } else if (destNode.type === 'notable' && destNode.palette === 'crimson') {
        branchColor = 'amber';
      }

      destNode.allocColor = branchColor;
      edge.allocColor = branchColor;

      plannedNodes.push(cand.to);
      plannedEdges.push({
        from: cand.from,
        to: cand.to,
        edgeIdx: cand.edgeIdx,
        branchColor
      });

      sumX += destNode.x;
      sumY += destNode.y;
      enqueueNeighbors(cand.to);
    }

    // Close circular notable wheel arcs where both ends belong to the single-starter build
    for (let i = 0; i < TREE.edges.length; i++) {
      const e = TREE.edges[i];
      if (!e.inPlan && e.kind === 'wheel' && visited.has(e.a) && visited.has(e.b)) {
        e.inPlan = true;
        e.allocColor = TREE.nodes[e.b].allocColor;
        plannedEdges.push({
          from: e.a,
          to: e.b,
          edgeIdx: i,
          branchColor: e.allocColor
        });
      }
    }

    planEdges = plannedEdges;
    planNodeIds = plannedNodes;
    planCentroid = {
      x: sumX / Math.max(1, plannedNodes.length),
      y: sumY / Math.max(1, plannedNodes.length)
    };
    pinkCompletedCount = 0;
    greenCompletedCount = 0;
  }

  /* ------------------------------------------------------------------------
     5-PHASE MOCK BUILD IMPORT CHOREOGRAPHY
     blackhole (zoomed IN on single starter) -> pink_import (zooms out as pink
     fills from starter) -> green_chase (starts closer, zooms OUT as character
     levels from Lv 1 -> Keystones!) -> complete_hold -> collapse -> next class!
     ------------------------------------------------------------------------ */
  let phase = 'blackhole';
  let phaseTimer = 0;
  let blackholeIntensity = 0;
  let blackholeDetonated = false;

  // Dynamic smooth camera focus (world space) & zoom multiplier!
  let camFocusX = 0;
  let camFocusY = 0;
  let camZoomMult = 1.48;
  let targetFocusX = 0;
  let targetFocusY = 0;
  let targetZoomMult = 1.48;

  const pinkRunners = [];
  const greenRunners = [];
  const hitRings = [];
  const shockwaves = [];

  const pinkQueued = new Set();
  const greenQueued = new Set();
  const pinkDone = new Set();
  const greenDone = new Set();
  const greenReadyQueue = [];

  let planChildren = new Map();

  function buildPlanChildrenMap() {
    planChildren = new Map();
    for (let i = 0; i < planEdges.length; i++) {
      const pe = planEdges[i];
      if (!planChildren.has(pe.from)) planChildren.set(pe.from, []);
      planChildren.get(pe.from).push(pe);
    }
  }

  function spawnHitRing(node, paletteKey, scaleMult = 1.0) {
    const isKeystone = node.type === 'keystone';
    const isNotable = node.type === 'notable' || node.type === 'socket' || node.type === 'start';
    const isMajor = node.type === 'highway';
    const maxR = (isKeystone ? 76 : isNotable ? 50 : isMajor ? 28 : 18) * scaleMult;
    const duration = isKeystone ? 1.05 : isNotable ? 0.78 : isMajor ? 0.56 : 0.44;

    hitRings.push({
      wx: node.x,
      wy: node.y,
      wz: node.z,
      radius: 4,
      maxRadius: maxR,
      life: 0,
      maxLife: duration,
      palette: paletteKey || node.palette,
      doubleRing: isKeystone || isNotable
    });
  }

  function spawnBeamSparks(node, paletteKey, count) {
    const pal = PALETTES[paletteKey] || PALETTES.gold;
    for (let i = 0; i < count; i++) {
      const angle = Math.random() * Math.PI * 2;
      const spread = (Math.random() * 0.9 + 0.1) * (node.type === 'keystone' ? 15 : 10);
      beamSparks.push({
        wx: node.x + Math.cos(angle) * spread,
        wy: node.y + Math.sin(angle) * spread,
        wz: node.z + 5,
        vz: 50 + Math.random() * 98,
        driftX: (Math.random() - 0.5) * 14,
        driftY: (Math.random() - 0.5) * 14,
        life: 0,
        maxLife: 0.75 + Math.random() * 0.95,
        size: 1.3 + Math.random() * 2.1,
        rgb: pal.rgb
      });
    }
  }

  function triggerNodeLightBeam(node, paletteKey, isAllocation = true) {
    const isKeystone = node.type === 'keystone';
    const isNotable = node.type === 'notable';
    const isSocket = node.type === 'socket';
    const isStart = node.type === 'start';

    if (!isKeystone && !isNotable && !isSocket && !isStart) return;

    const power = isKeystone
      ? (isAllocation ? 1.90 : 1.35)
      : isNotable
        ? (isAllocation ? 1.48 : 1.02)
        : isSocket
          ? (isAllocation ? 1.28 : 0.88)
          : (isAllocation ? 1.15 : 0.80);

    node.beamEnergy = Math.max(node.beamEnergy, power);
    node.beamPalette = paletteKey;

    if (isAllocation) {
      if (isKeystone) {
        node.beamPersistent = 1.08;
        spawnBeamSparks(node, paletteKey, 16);
      } else if (isNotable) {
        node.beamPersistent = 0.70;
        spawnBeamSparks(node, paletteKey, 9);
      } else if (isSocket) {
        node.beamPersistent = 0.58;
        spawnBeamSparks(node, paletteKey, 7);
      } else if (isStart) {
        node.beamPersistent = 0.50;
        spawnBeamSparks(node, paletteKey, 6);
      }
    } else if (isKeystone || isNotable || isSocket || isStart) {
      node.beamPersistent = Math.max(
        node.beamPersistent,
        isKeystone ? 0.70 : isNotable ? 0.44 : isStart ? 0.38 : 0.34
      );
      spawnBeamSparks(node, 'pink', isKeystone ? 8 : 4);
    }
  }

  function startBlackholeImport(snapCamera = false) {
    phase = 'blackhole';
    phaseTimer = 0;
    blackholeDetonated = false;
    pinkRunners.length = 0;
    greenRunners.length = 0;
    pinkQueued.clear();
    greenQueued.clear();
    pinkDone.clear();
    greenDone.clear();
    greenReadyQueue.length = 0;

    generateSingleStarterBlueprint(buildCycle);
    buildPlanChildrenMap();
    buildCycle += 1;

    const sn = TREE.nodes[activeStartId];
    targetFocusX = sn.x;
    targetFocusY = sn.y;
    targetZoomMult = 1.50;
    if (snapCamera) {
      camFocusX = sn.x;
      camFocusY = sn.y;
      camZoomMult = 1.50;
    }

    for (let i = 0; i < accretionStreams.length; i++) {
      accretionStreams[i].radius = 52 + Math.random() * 270;
    }
  }

  function launchPinkFrom(nodeId, delayBase = 0) {
    const children = planChildren.get(nodeId);
    if (!children) return;
    for (let i = 0; i < children.length; i++) {
      const pe = children[i];
      if (pinkQueued.has(pe.edgeIdx)) continue;
      pinkQueued.add(pe.edgeIdx);
      pinkRunners.push({
        from: pe.from,
        to: pe.to,
        edgeIdx: pe.edgeIdx,
        t: 0,
        wait: delayBase + i * 0.025,
        speed: 7.4 + Math.random() * 2.0
      });
    }
  }

  function beginPinkImportFlood() {
    phase = 'pink_import';
    phaseTimer = 0;
    const starter = TREE.nodes[activeStartId];
    starter.pinkLevel = 1.0;
    starter.hitFlash = 1.4;
    starter.hitPalette = 'pink';
    pinkDone.add(activeStartId);
    pinkCompletedCount = 1;

    // Dual-ring event horizon blast centered right on the single Starter Node!
    shockwaves.push({
      wx: starter.x, wy: starter.y, wz: starter.z, radius: 14, speed: 500, life: 0, maxLife: 1.35, palette: 'pink'
    });
    shockwaves.push({
      wx: starter.x, wy: starter.y, wz: starter.z, radius: 6, speed: 370, life: 0, maxLife: 1.45, palette: 'gold'
    });
    spawnHitRing(starter, 'pink', 1.75);
    triggerNodeLightBeam(starter, 'pink', false);

    launchPinkFrom(activeStartId, 0.05);
  }

  function enqueueGreenChildren(nodeId) {
    const children = planChildren.get(nodeId);
    if (!children) return;
    for (let i = 0; i < children.length; i++) {
      const pe = children[i];
      if (greenQueued.has(pe.edgeIdx)) continue;
      greenQueued.add(pe.edgeIdx);
      greenReadyQueue.push(pe);
    }
  }

  function pumpGreenRunners() {
    const MAX_GREEN_FRONTS = 2; // Crisp readable single-build leveling progression!
    while (greenRunners.length < MAX_GREEN_FRONTS && greenReadyQueue.length > 0) {
      const pe = greenReadyQueue.shift();
      const dest = TREE.nodes[pe.to];
      const baseSpeed =
        dest.type === 'keystone'
          ? 2.15
          : dest.type === 'notable' || dest.type === 'socket'
            ? 2.60
            : 3.15;
      greenRunners.push({
        from: pe.from,
        to: pe.to,
        edgeIdx: pe.edgeIdx,
        branchColor: pe.branchColor,
        t: 0,
        wait: 0.03,
        speed: baseSpeed * (0.92 + Math.random() * 0.2)
      });
    }
  }

  function beginGreenLevelChase() {
    phase = 'green_chase';
    phaseTimer = 0;
    greenReadyQueue.length = 0;

    const starter = TREE.nodes[activeStartId];
    starter.allocLevel = 1.0;
    starter.allocColor = 'green';
    starter.hitFlash = 1.3;
    starter.hitPalette = 'green';
    greenDone.add(activeStartId);
    greenCompletedCount = 1;

    spawnHitRing(starter, 'green', 1.5);
    triggerNodeLightBeam(starter, 'green', true);
    enqueueGreenChildren(activeStartId);
    pumpGreenRunners();
  }

  function beginCollapseToBlackhole() {
    phase = 'collapse';
    phaseTimer = 0;
    collapseWisps.length = 0;

    // Pull all lit nodes straight into the NEXT build's Class-Start Node!
    const nextArch = BUILD_ARCHETYPES[buildCycle % BUILD_ARCHETYPES.length];
    const nextStarter = TREE.nodes[TREE.startIds[nextArch.startArm]];

    for (let i = 0; i < planNodeIds.length; i++) {
      const n = TREE.nodes[planNodeIds[i]];
      if (n.type === 'small' && i % 2 !== 0) continue;
      const dx = n.x - nextStarter.x;
      const dy = n.y - nextStarter.y;
      const dist = Math.max(12, Math.hypot(dx, dy));
      const pal = PALETTES[n.allocColor] || PALETTES.green;
      collapseWisps.push({
        targetX: nextStarter.x,
        targetY: nextStarter.y,
        targetZ: nextStarter.z,
        angle: Math.atan2(dy, dx),
        radius: dist,
        startRadius: dist,
        wz: n.z,
        delay: (1 - Math.min(1, dist / 900)) * 0.28 + Math.random() * 0.22,
        life: 0,
        maxLife: 1.0 + Math.random() * 0.42,
        spin: 3.4 + Math.random() * 2.2,
        size: n.type === 'keystone' ? 3.2 : n.type === 'notable' ? 2.4 : 1.6,
        rgb: i % 3 === 0 ? PALETTES.pink.rgb : pal.rgb
      });
    }
  }

  /* ------------------------------------------------------------------------
     CAMERA, INTERACTION & MOTION STATE (ZERO SCROLL COUPLING!)
     ------------------------------------------------------------------------ */
  let width = window.innerWidth;
  let height = window.innerHeight;
  let dpr = Math.min(window.devicePixelRatio || 1, 2);

  let isPaused = prefersReducedMotion;
  let isTabHidden = document.hidden;
  let rafId = null;
  let lastTs = 0;
  let simTime = 0;

  let pointerActive = false;
  let pointerX = -9999;
  let pointerY = -9999;
  let targetMouseX = 0;
  let targetMouseY = 0;
  let smoothMouseX = 0;
  let smoothMouseY = 0;

  const pulseRings = [0.22, 0.72];

  const cam = {
    cx: 0,
    cy: 0,
    fx: 0,
    fy: 0,
    fov: 1080,
    dist: 1120,
    cosY: 1,
    sinY: 0,
    cosP: 1,
    sinP: 0,
    cosR: 1,
    sinR: 0
  };

  function resize() {
    width = window.innerWidth;
    height = window.innerHeight;
    const pixelArea = width * height;
    dpr = pixelArea > 3200000 ? 1 : Math.min(window.devicePixelRatio || 1, 2);
    canvas.width = Math.max(1, Math.floor(width * dpr));
    canvas.height = Math.max(1, Math.floor(height * dpr));
    if (isPaused) renderFrame(0);
  }

  function configureCamera(viewH, centerOffsetY, yawOffset = 0) {
    const isMobile = width < 768;
    const isTablet = width >= 768 && width < 1120;

    if (isMobile) {
      cam.cx = width * 0.50;
      cam.cy = centerOffsetY + viewH * 0.36;
    } else if (isTablet) {
      cam.cx = width * 0.46;
      cam.cy = centerOffsetY + viewH * 0.38;
    } else {
      // Desktop: Focal point sits unobstructed right in the Hero sweet spot!
      cam.cx = width * 0.395;
      cam.cy = centerOffsetY + viewH * 0.32;
    }

    cam.fx = camFocusX;
    cam.fy = camFocusY;

    const refSpan = isMobile ? Math.min(width, viewH) * 1.12 : Math.min(width * 0.90, viewH * 1.22);
    const baseZoom = Math.max(0.50, Math.min(0.95, refSpan / 1110));
    const breathScale = 1.0 + Math.sin(simTime * 0.34) * 0.014;
    const effectiveZoom = baseZoom * camZoomMult * breathScale;

    cam.fov = 1080;
    cam.dist = 1140 / effectiveZoom;

    const yaw = -0.18 + simTime * 0.014 + yawOffset + smoothMouseX * 0.075;
    const pitch = (isMobile ? 0.34 : 0.42) + smoothMouseY * 0.065;
    const roll = -0.10 + Math.sin(simTime * 0.12) * 0.022 - smoothMouseX * 0.035;

    cam.cosY = Math.cos(yaw);
    cam.sinY = Math.sin(yaw);
    cam.cosP = Math.cos(pitch);
    cam.sinP = Math.sin(pitch);
    cam.cosR = Math.cos(roll);
    cam.sinR = Math.sin(roll);
  }

  function project3D(wx, wy, wz, out) {
    // Translate relative to smoothly animated camera focus so zoom-in stays locked on the Starter Node!
    const lx = wx - cam.fx;
    const ly = wy - cam.fy;

    const x1 = lx * cam.cosY - ly * cam.sinY;
    const y1 = lx * cam.sinY + ly * cam.cosY;
    const z1 = wz;

    const x2 = x1;
    const y2 = y1 * cam.cosP - z1 * cam.sinP;
    const z2 = y1 * cam.sinP + z1 * cam.cosP;

    const x3 = x2 * cam.cosR + z2 * cam.sinR;
    const y3 = y2;
    const z3 = -x2 * cam.sinR + z2 * cam.cosR;

    const depth = z3 + cam.dist;
    const persp = cam.fov / Math.max(180, depth);

    out.sx = cam.cx + x3 * persp;
    out.sy = cam.cy + y3 * persp;
    out.sz = depth;
    out.persp = persp;
    return out;
  }

  /* ------------------------------------------------------------------------
     SIMULATION STEP (Single-Starter Progression + Dynamic Zoom-Out!)
     ------------------------------------------------------------------------ */
  function stepSimulation(dt) {
    simTime += dt;
    phaseTimer += dt;

    smoothMouseX += (targetMouseX - smoothMouseX) * Math.min(1, dt * 4.5);
    smoothMouseY += (targetMouseY - smoothMouseY) * Math.min(1, dt * 4.5);

    const starter = TREE.nodes[activeStartId];

    // Compute dynamic cinematic camera focus & zoom-out target for the current phase!
    if (phase === 'blackhole') {
      targetFocusX = starter.x;
      targetFocusY = starter.y;
      targetZoomMult = 1.54 + blackholeIntensity * 0.06; // Dramatic close-up on single Starter Node!
    } else if (phase === 'pink_import') {
      const pinkFrac = Math.min(1, pinkCompletedCount / Math.max(1, planNodeIds.length));
      // Smoothly pull out as the pink target build fans out from the Starter Node!
      const pull = Math.pow(pinkFrac, 0.72);
      targetFocusX = starter.x + (planCentroid.x - starter.x) * pull * 0.72;
      targetFocusY = starter.y + (planCentroid.y - starter.y) * pull * 0.72;
      targetZoomMult = 1.50 - pull * 0.54; // 1.50x -> 0.96x
    } else if (phase === 'green_chase') {
      const chaseFrac = Math.min(1, greenCompletedCount / Math.max(1, planNodeIds.length));
      // Ease into the starter region at Lv 1, then steadily zoom OUT all the way to Keystones!
      const easeOut = Math.pow(chaseFrac, 0.78);
      targetFocusX = starter.x + (planCentroid.x - starter.x) * (0.20 + easeOut * 0.75);
      targetFocusY = starter.y + (planCentroid.y - starter.y) * (0.20 + easeOut * 0.75);
      targetZoomMult = 1.32 - easeOut * 0.54; // 1.32x (close Lv 1 icons) -> 0.78x (full zoomed-out build!)
    } else if (phase === 'complete_hold') {
      targetFocusX = planCentroid.x * 0.85;
      targetFocusY = planCentroid.y * 0.85;
      targetZoomMult = 0.76; // Full majestic wide view of completed single-starter build!
    } else if (phase === 'collapse') {
      const nextArch = BUILD_ARCHETYPES[buildCycle % BUILD_ARCHETYPES.length];
      const nextStarter = TREE.nodes[TREE.startIds[nextArch.startArm]];
      targetFocusX = nextStarter.x;
      targetFocusY = nextStarter.y;
      targetZoomMult = 1.48; // Smoothly glide & zoom into the next class Starter Node!
    }

    // Silky damped spring interpolation for camera pan + zoom-out
    const camLerp = 1 - Math.exp(-dt * (phase === 'collapse' ? 2.4 : 1.75));
    camFocusX += (targetFocusX - camFocusX) * camLerp;
    camFocusY += (targetFocusY - camFocusY) * camLerp;
    camZoomMult += (targetZoomMult - camZoomMult) * camLerp;

    // Expanding ambient pulse rings
    for (let i = 0; i < pulseRings.length; i++) {
      pulseRings[i] = (pulseRings[i] + dt * 0.068) % 1;
    }

    // Starfield & spiral dust drift
    const pullFactor = blackholeIntensity > 0.05 ? -blackholeIntensity * 130 : 0;
    for (let i = 0; i < stars.length; i++) {
      const s = stars[i];
      s.radius += (s.speed + pullFactor * 0.35) * dt;
      s.angle += (0.010 + blackholeIntensity * 0.08) * dt;
      if (s.radius > 1280) {
        s.radius = 55 + rng() * 140;
        s.angle = rng() * Math.PI * 2;
      } else if (s.radius < 38) {
        s.radius = 900 + rng() * 340;
        s.angle = rng() * Math.PI * 2;
      }
    }

    for (let i = 0; i < spiralDust.length; i++) {
      const d = spiralDust[i];
      d.radius += (d.speed + pullFactor * 0.5) * dt;
      if (d.radius > 760) d.radius = 70 + rng() * 95;
      else if (d.radius < 40) d.radius = 580 + rng() * 160;
    }

    if (blackholeIntensity > 0.01) {
      for (let i = 0; i < accretionStreams.length; i++) {
        const a = accretionStreams[i];
        const invR = Math.max(0.28, 150 / Math.max(28, a.radius));
        a.angle += a.speed * invR * (0.65 + blackholeIntensity * 1.45) * dt;
        a.radius -= a.infall * (0.45 + blackholeIntensity * 1.35) * dt;
        if (a.radius < 16) {
          a.radius = 190 + Math.random() * 180;
          a.angle = Math.random() * Math.PI * 2;
        }
      }
    }

    // Decay hit flashes, hover, and settle light beams toward their persistent beacon floor
    const flashDecay = Math.exp(-dt * 3.1);
    const hoverDecay = Math.exp(-dt * 4.2);
    const beamDecay = Math.exp(-dt * 1.05);
    for (let i = 0; i < TREE.nodes.length; i++) {
      const n = TREE.nodes[i];
      n.hitFlash *= flashDecay;
      n.hover *= hoverDecay;
      if (n.beamEnergy > n.beamPersistent) {
        n.beamEnergy = n.beamPersistent + (n.beamEnergy - n.beamPersistent) * beamDecay;
      } else if (n.beamEnergy < n.beamPersistent) {
        n.beamEnergy += (n.beamPersistent - n.beamEnergy) * Math.min(1, dt * 3.0);
      }
      if (n.type === 'keystone' && n.beamEnergy > 0.45 && Math.random() < dt * 3.4) {
        spawnBeamSparks(n, n.beamPalette, 1);
      }
    }
    for (let i = 0; i < TREE.edges.length; i++) {
      TREE.edges[i].hitFlash *= flashDecay;
    }

    // ---- PHASE 1: BLACKHOLE SINGULARITY ON SINGLE STARTER NODE (~2.15s) ----
    if (phase === 'blackhole') {
      const dur = 2.15;
      const p = Math.min(1, phaseTimer / dur);
      if (p < 0.78) {
        blackholeIntensity = Math.pow(p / 0.78, 0.7);
      } else {
        const snap = (p - 0.78) / 0.22;
        blackholeIntensity = Math.max(0, 1.0 - snap * snap * 1.15);
      }
      if (p >= 0.94 && !blackholeDetonated) {
        blackholeDetonated = true;
        blackholeIntensity = 0;
        beginPinkImportFlood();
      }
    }

    // ---- PHASE 2: ALL-PINK SINGLE-STARTER TARGET BUILD FLOOD ----
    else if (phase === 'pink_import') {
      blackholeIntensity *= Math.exp(-dt * 6.0);
      for (let i = pinkRunners.length - 1; i >= 0; i--) {
        const r = pinkRunners[i];
        if (r.wait > 0) {
          r.wait -= dt;
          continue;
        }
        r.t += r.speed * dt;
        if (r.t >= 1) {
          pinkRunners.splice(i, 1);
          const edge = TREE.edges[r.edgeIdx];
          const dest = TREE.nodes[r.to];
          edge.pinkLevel = 1.0;
          edge.hitFlash = 0.95;
          edge.hitPalette = 'pink';
          if (!pinkDone.has(dest.id)) {
            pinkDone.add(dest.id);
            pinkCompletedCount += 1;
            dest.pinkLevel = 1.0;
            dest.hitFlash = 1.0;
            dest.hitPalette = 'pink';
            spawnHitRing(dest, 'pink', dest.type === 'keystone' ? 1.25 : 0.92);
            triggerNodeLightBeam(dest, 'pink', false);
            launchPinkFrom(dest.id, 0.012);
          }
        }
      }

      if ((pinkRunners.length === 0 && phaseTimer > 1.2) || phaseTimer > 4.0) {
        for (let i = 0; i < planEdges.length; i++) TREE.edges[planEdges[i].edgeIdx].pinkLevel = 1.0;
        for (let i = 0; i < planNodeIds.length; i++) TREE.nodes[planNodeIds[i]].pinkLevel = 1.0;
        if (phaseTimer > 3.0 || (pinkRunners.length === 0 && phaseTimer > 2.0)) {
          beginGreenLevelChase();
        }
      }
    }

    // ---- PHASE 3: EMERALD GREEN LEVEL-UP CHASER (ZOOMING OUT AS YOU LEVEL!) ----
    else if (phase === 'green_chase') {
      for (let i = greenRunners.length - 1; i >= 0; i--) {
        const r = greenRunners[i];
        if (r.wait > 0) {
          r.wait -= dt;
          continue;
        }
        r.t += r.speed * dt;
        if (r.t >= 1) {
          greenRunners.splice(i, 1);
          const edge = TREE.edges[r.edgeIdx];
          const dest = TREE.nodes[r.to];
          const beamColor = dest.type === 'keystone' ? dest.allocColor : (r.branchColor || 'green');

          edge.allocLevel = 1.0;
          edge.hitFlash = 1.1;
          edge.hitPalette = r.branchColor || 'green';

          if (!greenDone.has(dest.id)) {
            greenDone.add(dest.id);
            greenCompletedCount += 1;
            dest.allocLevel = 1.0;
            dest.hitFlash = dest.type === 'keystone' ? 1.65 : 1.15;
            dest.hitPalette = beamColor;

            spawnHitRing(dest, beamColor, dest.type === 'keystone' ? 1.48 : 1.05);
            triggerNodeLightBeam(dest, beamColor, true);

            if (dest.type === 'keystone') {
              shockwaves.push({
                wx: dest.x, wy: dest.y, wz: dest.z,
                radius: 8, speed: 240, life: 0, maxLife: 0.95, palette: beamColor
              });
            }

            enqueueGreenChildren(dest.id);
          }
        }
      }

      pumpGreenRunners();

      if (greenRunners.length === 0 && greenReadyQueue.length === 0) {
        phase = 'complete_hold';
        phaseTimer = 0;
        shockwaves.push({
          wx: starter.x, wy: starter.y, wz: starter.z, radius: 14, speed: 460, life: 0, maxLife: 1.35, palette: 'green'
        });
        for (let i = 0; i < planNodeIds.length; i++) {
          const n = TREE.nodes[planNodeIds[i]];
          if (n.type === 'keystone' || n.type === 'notable') {
            n.beamEnergy = Math.max(n.beamEnergy, n.type === 'keystone' ? 1.55 : 0.95);
            n.hitFlash = 0.85;
          }
        }
      }
    }

    // ---- PHASE 4: COMPLETED BUILD SHOWCASE HOLD (~2.8s) ----
    else if (phase === 'complete_hold') {
      if (phaseTimer >= 2.8) {
        beginCollapseToBlackhole();
      }
    }

    // ---- PHASE 5: SINGULARITY COLLAPSE INTO NEXT CLASS STARTER ----
    else if (phase === 'collapse') {
      const dur = 1.65;
      const p = Math.min(1, phaseTimer / dur);
      blackholeIntensity = Math.min(1, p * 1.15);

      for (let i = 0; i < TREE.nodes.length; i++) {
        const n = TREE.nodes[i];
        const drain = dt * (1.3 + n.rNorm * 1.4);
        n.allocLevel = Math.max(0, n.allocLevel - drain);
        n.pinkLevel = Math.max(0, n.pinkLevel - drain);
        n.beamPersistent = Math.max(0, n.beamPersistent - drain * 1.5);
        n.beamEnergy = Math.max(0, n.beamEnergy - drain * 1.6);
      }
      for (let i = 0; i < TREE.edges.length; i++) {
        const e = TREE.edges[i];
        const drain = dt * 1.9;
        e.allocLevel = Math.max(0, e.allocLevel - drain);
        e.pinkLevel = Math.max(0, e.pinkLevel - drain);
      }

      for (let i = collapseWisps.length - 1; i >= 0; i--) {
        const w = collapseWisps[i];
        if (w.delay > 0) {
          w.delay -= dt;
          continue;
        }
        w.life += dt;
        const wp = Math.min(1, w.life / w.maxLife);
        const easeIn = wp * wp * wp;
        w.radius = w.startRadius * (1 - easeIn);
        w.angle += w.spin * (1 + wp * 3.0) * dt;
        if (wp >= 1) collapseWisps.splice(i, 1);
      }

      if (phaseTimer >= dur) {
        startBlackholeImport(false);
      }
    }

    for (let i = hitRings.length - 1; i >= 0; i--) {
      const hr = hitRings[i];
      hr.life += dt;
      const p = Math.min(1, hr.life / hr.maxLife);
      const eased = 1 - Math.pow(1 - p, 3);
      hr.radius = 4 + (hr.maxRadius - 4) * eased;
      if (hr.life >= hr.maxLife) hitRings.splice(i, 1);
    }

    for (let i = shockwaves.length - 1; i >= 0; i--) {
      const sw = shockwaves[i];
      sw.life += dt;
      sw.radius += dt * (sw.speed || 360);
      if (sw.life >= sw.maxLife) shockwaves.splice(i, 1);
    }

    for (let i = beamSparks.length - 1; i >= 0; i--) {
      const sp = beamSparks[i];
      sp.life += dt;
      sp.wz += sp.vz * dt;
      sp.wx += sp.driftX * dt;
      sp.wy += sp.driftY * dt;
      if (sp.life >= sp.maxLife) beamSparks.splice(i, 1);
    }
  }

  /* ------------------------------------------------------------------------
     RENDER PASSES
     ------------------------------------------------------------------------ */
  const tmpPt = { sx: 0, sy: 0, sz: 0, persp: 1 };
  const tmpPt2 = { sx: 0, sy: 0, sz: 0, persp: 1 };

  function drawNebulaBackdrop() {
    ctx.save();
    ctx.globalCompositeOperation = 'lighter';

    const starter = TREE.nodes[activeStartId];
    project3D(starter.x, starter.y, -24, tmpPt);
    const coreRad = 460 * tmpPt.persp;
    const pinkGlow = phase === 'pink_import' || phase === 'blackhole' ? 0.90 : 0.44;
    const greenGlow = phase === 'green_chase' || phase === 'complete_hold' ? 0.68 : 0.16;

    ctx.globalAlpha = 0.68;
    ctx.drawImage(SPRITES.nebulaGold, tmpPt.sx - coreRad, tmpPt.sy - coreRad, coreRad * 2, coreRad * 2);

    ctx.globalAlpha = pinkGlow;
    const pinkRad = coreRad * (0.85 + blackholeIntensity * 0.25);
    ctx.drawImage(SPRITES.nebulaPink, tmpPt.sx - pinkRad, tmpPt.sy - pinkRad, pinkRad * 2, pinkRad * 2);

    if (greenGlow > 0.1) {
      ctx.globalAlpha = greenGlow;
      const gRad = coreRad * 0.88;
      ctx.drawImage(SPRITES.nebulaGreen, tmpPt.sx - gRad, tmpPt.sy - gRad, gRad * 2, gRad * 2);
    }

    const lobes = [
      { r: 300, a: -0.45, z: -26, sprite: SPRITES.nebulaCyan, size: 370, alpha: 0.70 },
      { r: 340, a: 0.62, z: -30, sprite: SPRITES.nebulaGreen, size: 350, alpha: 0.62 },
      { r: 320, a: 1.75, z: -26, sprite: SPRITES.nebulaGold, size: 380, alpha: 0.72 },
      { r: 350, a: 2.85, z: -28, sprite: SPRITES.nebulaPink, size: 380, alpha: 0.74 },
      { r: 360, a: 3.95, z: -24, sprite: SPRITES.nebulaViolet, size: 340, alpha: 0.66 },
      { r: 410, a: -1.15, z: -24, sprite: SPRITES.nebulaPink, size: 350, alpha: 0.66 }
    ];

    for (let i = 0; i < lobes.length; i++) {
      const lb = lobes[i];
      const p = spiralCoord(lb.r, lb.a, 0, lb.z);
      project3D(p.x, p.y, p.z, tmpPt);
      const rad = lb.size * tmpPt.persp;
      ctx.globalAlpha = lb.alpha * (0.88 + 0.12 * Math.sin(simTime * 0.55 + i));
      ctx.drawImage(lb.sprite, tmpPt.sx - rad, tmpPt.sy - rad, rad * 2, rad * 2);
    }

    ctx.restore();
  }

  function drawStarfield() {
    ctx.save();
    for (let i = 0; i < stars.length; i++) {
      const s = stars[i];
      const wx = Math.cos(s.angle) * s.radius;
      const wy = Math.sin(s.angle) * s.radius;
      project3D(wx, wy, s.z, tmpPt);
      if (tmpPt.sx < -20 || tmpPt.sx > width + 20 || tmpPt.sy < -20 || tmpPt.sy > height + 20) continue;

      const radialFade =
        Math.min(1, (s.radius - 38) / 130) * Math.min(1, (1280 - s.radius) / 220);
      const twinkle = 0.64 + 0.36 * Math.sin(simTime * s.twinkleSpeed + s.phase);
      const alpha = Math.max(0, s.alpha * radialFade * twinkle * Math.min(1.18, tmpPt.persp));
      if (alpha < 0.03) continue;

      const rad = Math.max(0.55, s.size * tmpPt.persp);
      ctx.fillStyle = `rgba(${s.color}, ${alpha.toFixed(3)})`;
      ctx.beginPath();
      ctx.arc(tmpPt.sx, tmpPt.sy, rad, 0, Math.PI * 2);
      ctx.fill();

      if (s.heroGlint && rad > 1.0) {
        const armLen = rad * 4.4;
        ctx.strokeStyle = `rgba(${s.color}, ${(alpha * 0.50).toFixed(3)})`;
        ctx.lineWidth = 0.8;
        ctx.beginPath();
        ctx.moveTo(tmpPt.sx - armLen, tmpPt.sy);
        ctx.lineTo(tmpPt.sx + armLen, tmpPt.sy);
        ctx.moveTo(tmpPt.sx, tmpPt.sy - armLen);
        ctx.lineTo(tmpPt.sx, tmpPt.sy + armLen);
        ctx.stroke();
      }
    }

    ctx.globalCompositeOperation = 'lighter';
    for (let i = 0; i < spiralDust.length; i++) {
      const d = spiralDust[i];
      const p = spiralCoord(d.radius, d.baseAngle, d.spread, d.zOff);
      project3D(p.x, p.y, p.z, tmpPt);
      if (tmpPt.sx < -12 || tmpPt.sx > width + 12 || tmpPt.sy < -12 || tmpPt.sy > height + 12) continue;

      const fade =
        Math.min(1, (d.radius - 45) / 110) * Math.min(1, (760 - d.radius) / 150);
      const shimmer = 0.70 + 0.30 * Math.sin(simTime * 1.6 + d.phase);
      const alpha = d.alpha * fade * shimmer * Math.min(1.15, tmpPt.persp);
      if (alpha < 0.04) continue;
      ctx.fillStyle = `rgba(${d.color}, ${alpha.toFixed(3)})`;
      ctx.beginPath();
      ctx.arc(tmpPt.sx, tmpPt.sy, Math.max(0.55, d.size * tmpPt.persp), 0, Math.PI * 2);
      ctx.fill();
    }
    ctx.restore();
  }

  function drawAstrolabeRings() {
    ctx.save();
    const rings = [
      { r: 96, alpha: 0.25, width: 1.0, ticks: 24, tickLen: 6 },
      { r: 218, alpha: 0.20, width: 1.0, ticks: 60, tickLen: 7 },
      { r: 414, alpha: 0.19, width: 1.05, ticks: 96, tickLen: 9 },
      { r: 588, alpha: 0.22, width: 1.15, ticks: 120, tickLen: 12 }
    ];

    const segs = 96;
    for (let ri = 0; ri < rings.length; ri++) {
      const ring = rings[ri];
      const dish = -Math.pow(ring.r / MAX_TREE_R, 1.85) * 56;

      ctx.strokeStyle = `rgba(208, 176, 114, ${ring.alpha})`;
      ctx.lineWidth = ring.width;
      ctx.beginPath();
      for (let s = 0; s <= segs; s++) {
        const a = (s / segs) * Math.PI * 2;
        project3D(Math.cos(a) * ring.r, Math.sin(a) * ring.r, dish, tmpPt);
        if (s === 0) ctx.moveTo(tmpPt.sx, tmpPt.sy);
        else ctx.lineTo(tmpPt.sx, tmpPt.sy);
      }
      ctx.stroke();

      ctx.beginPath();
      for (let t = 0; t < ring.ticks; t++) {
        const a = (t / ring.ticks) * Math.PI * 2;
        const isMajor = t % 6 === 0;
        const len = isMajor ? ring.tickLen : ring.tickLen * 0.45;
        project3D(Math.cos(a) * ring.r, Math.sin(a) * ring.r, dish, tmpPt);
        project3D(Math.cos(a) * (ring.r - len), Math.sin(a) * (ring.r - len), dish, tmpPt2);
        ctx.moveTo(tmpPt.sx, tmpPt.sy);
        ctx.lineTo(tmpPt2.sx, tmpPt2.sy);
      }
      ctx.strokeStyle = `rgba(218, 188, 126, ${(ring.alpha * 0.85).toFixed(3)})`;
      ctx.lineWidth = 0.8;
      ctx.stroke();
    }

    // 6 radial sector dividers
    ctx.strokeStyle = 'rgba(200, 168, 107, 0.10)';
    ctx.lineWidth = 0.85;
    ctx.beginPath();
    for (let k = 0; k < 6; k++) {
      const a = k * (Math.PI / 3) - Math.PI / 6;
      project3D(Math.cos(a) * 96, Math.sin(a) * 96, 0, tmpPt);
      project3D(Math.cos(a) * 760, Math.sin(a) * 760, -72, tmpPt2);
      ctx.moveTo(tmpPt.sx, tmpPt.sy);
      ctx.lineTo(tmpPt2.sx, tmpPt2.sy);
    }
    ctx.stroke();

    // Expanding pulse rings radiating from the active Class Starter!
    const starter = TREE.nodes[activeStartId];
    ctx.globalCompositeOperation = 'lighter';
    for (let p = 0; p < pulseRings.length; p++) {
      const prog = pulseRings[p];
      const r = 45 + prog * 620;
      const fade = Math.sin(prog * Math.PI) * 0.18;
      if (fade < 0.01) continue;

      ctx.strokeStyle =
        p === 0
          ? `rgba(246, 98, 188, ${fade.toFixed(3)})`
          : `rgba(58, 228, 156, ${(fade * 0.85).toFixed(3)})`;
      ctx.lineWidth = 1.5;
      ctx.beginPath();
      for (let s = 0; s <= 72; s++) {
        const a = (s / 72) * Math.PI * 2;
        project3D(starter.x + Math.cos(a) * r, starter.y + Math.sin(a) * r, starter.z - 16, tmpPt);
        if (s === 0) ctx.moveTo(tmpPt.sx, tmpPt.sy);
        else ctx.lineTo(tmpPt.sx, tmpPt.sy);
      }
      ctx.stroke();
    }
    ctx.restore();
  }

  /* ------------------------------------------------------------------------
     18 CIRCULAR NOTABLE WHEEL CENTERS WITH REAL POE 2 1.0 MASTERY MEDALLIONS!
     (Replaces every generic '+' crosshair with real PoE 2 1.0 Mastery art!)
     ------------------------------------------------------------------------ */
  function drawMasteryWheelRings() {
    ctx.save();
    for (let i = 0; i < TREE.wheels.length; i++) {
      const w = TREE.wheels[i];
      const notable = TREE.nodes[w.notableId];
      const allocE = notable ? notable.allocLevel : 0;
      const pinkE = notable ? notable.pinkLevel : 0;
      const energy = Math.min(1, Math.max(allocE, pinkE * 0.85) + (notable ? notable.hitFlash : 0));
      const pal =
        allocE > 0.35
          ? (PALETTES[notable.allocColor] || PALETTES.green)
          : pinkE > 0.35
            ? PALETTES.pink
            : (PALETTES[w.palette] || PALETTES.gold);

      // Subtle projected circular mastery wheel bezel
      ctx.beginPath();
      for (let s = 0; s <= 24; s++) {
        const a = (s / 24) * Math.PI * 2;
        project3D(w.x + Math.cos(a) * w.radius, w.y + Math.sin(a) * w.radius, w.z, tmpPt);
        if (s === 0) ctx.moveTo(tmpPt.sx, tmpPt.sy);
        else ctx.lineTo(tmpPt.sx, tmpPt.sy);
      }
      ctx.strokeStyle =
        energy > 0.25
          ? `rgba(${pal.rgb}, ${(0.28 + energy * 0.36).toFixed(3)})`
          : `rgba(${(PALETTES[w.palette] || PALETTES.gold).rgb}, 0.16)`;
      ctx.lineWidth = energy > 0.25 ? 1.2 : 0.85;
      ctx.stroke();

      // Real PoE 2 1.0 Mastery Medallion icon dead-center inside the wheel!
      project3D(w.x, w.y, w.z, tmpPt);
      if (tmpPt.sx < -60 || tmpPt.sx > width + 60 || tmpPt.sy < -60 || tmpPt.sy > height + 60) continue;

      const iconSize = Math.max(22, w.radius * 1.46 * tmpPt.persp);

      // Soft colored energy halo behind illuminated Mastery Medallions
      if (energy > 0.22) {
        ctx.save();
        ctx.globalCompositeOperation = 'lighter';
        ctx.globalAlpha = Math.min(0.84, energy * 0.65);
        const hr = iconSize * 1.05;
        ctx.drawImage(SPRITES[pal.glowKey], tmpPt.sx - hr, tmpPt.sy - hr, hr * 2, hr * 2);
        ctx.restore();
      }

      // Draw crisp real PoE 2 1.0 Mastery emblem (transparent circular medallion!)
      const iconAlpha = energy > 0.22 ? 1.0 : 0.64;
      drawAtlasIcon(w.masteryIconIdx, tmpPt.sx, tmpPt.sy, iconSize, iconAlpha);
    }
    ctx.restore();
  }

  /* ------------------------------------------------------------------------
     BLACKHOLE SINGULARITY VFX (Opens directly on the active Class Starter!)
     ------------------------------------------------------------------------ */
  function drawBlackholeVFX() {
    if (blackholeIntensity <= 0.02 && collapseWisps.length === 0) return;

    const bhNode =
      phase === 'collapse'
        ? TREE.nodes[TREE.startIds[BUILD_ARCHETYPES[buildCycle % BUILD_ARCHETYPES.length].startArm]]
        : TREE.nodes[activeStartId];

    project3D(bhNode.x, bhNode.y, bhNode.z, tmpPt);
    const p = tmpPt.persp;
    const bh = blackholeIntensity;

    ctx.save();

    if (collapseWisps.length > 0) {
      ctx.globalCompositeOperation = 'lighter';
      ctx.lineCap = 'round';
      for (let i = 0; i < collapseWisps.length; i++) {
        const w = collapseWisps[i];
        if (w.delay > 0) continue;
        const wp = Math.min(1, w.life / w.maxLife);
        const alpha = Math.sin(wp * Math.PI) * 0.92;
        const wx = w.targetX + Math.cos(w.angle) * w.radius;
        const wy = w.targetY + Math.sin(w.angle) * w.radius;
        const tailR = Math.min(w.startRadius, w.radius + 36 * (0.4 + wp));
        const tailA = w.angle - 0.18 * (1 + wp);
        const wz = w.wz * (1 - wp) + w.targetZ * wp;
        project3D(wx, wy, wz, tmpPt);
        project3D(w.targetX + Math.cos(tailA) * tailR, w.targetY + Math.sin(tailA) * tailR, wz, tmpPt2);

        ctx.strokeStyle = `rgba(${w.rgb}, ${alpha.toFixed(3)})`;
        ctx.lineWidth = Math.max(1.2, w.size * tmpPt.persp);
        ctx.beginPath();
        ctx.moveTo(tmpPt2.sx, tmpPt2.sy);
        ctx.lineTo(tmpPt.sx, tmpPt.sy);
        ctx.stroke();
      }
    }

    if (bh > 0.02) {
      // Swirling 3D Accretion Disk centered directly on the active Starter Node!
      ctx.globalCompositeOperation = 'lighter';
      ctx.lineCap = 'round';
      for (let i = 0; i < accretionStreams.length; i++) {
        const s = accretionStreams[i];
        const rFade = Math.min(1, (s.radius - 16) / 34) * Math.min(1, (340 - s.radius) / 120);
        const alpha = Math.max(0, rFade * bh * 0.86);
        if (alpha < 0.03) continue;

        const segs = 6;
        ctx.beginPath();
        for (let k = 0; k <= segs; k++) {
          const frac = k / segs;
          const a = s.angle - frac * s.arcLen;
          const r = s.radius + frac * 22;
          const z = bhNode.z + s.zOff * (1 - frac * 0.3) - Math.pow(r / 380, 1.5) * 20;
          project3D(bhNode.x + Math.cos(a) * r, bhNode.y + Math.sin(a) * r, z, tmpPt2);
          if (k === 0) ctx.moveTo(tmpPt2.sx, tmpPt2.sy);
          else ctx.lineTo(tmpPt2.sx, tmpPt2.sy);
        }
        ctx.strokeStyle = `rgba(${s.color}, ${alpha.toFixed(3)})`;
        ctx.lineWidth = Math.max(0.95, s.width * p * (0.72 + bh * 0.45));
        ctx.stroke();
      }

      const haloR = (38 + bh * 32) * p;
      ctx.globalAlpha = Math.min(0.95, bh * 0.90);
      ctx.drawImage(SPRITES.pink, bhNode.sx - haloR * 2.1, bhNode.sy - haloR * 2.1, haloR * 4.2, haloR * 4.2);
      ctx.globalAlpha = Math.min(0.75, bh * 0.65);
      ctx.drawImage(SPRITES.violet, bhNode.sx - haloR * 1.5, bhNode.sy - haloR * 1.5, haloR * 3.0, haloR * 3.0);

      // Pitch-black Event Horizon eclipsing the Starter Medallion until detonation
      ctx.globalCompositeOperation = 'source-over';
      ctx.globalAlpha = 1;
      const voidR = Math.max(12, (16 + bh * 22) * p);
      const voidG = ctx.createRadialGradient(bhNode.sx, bhNode.sy, voidR * 0.55, bhNode.sx, bhNode.sy, voidR * 1.35);
      voidG.addColorStop(0.0, 'rgba(2, 2, 5, 0.99)');
      voidG.addColorStop(0.68, 'rgba(4, 3, 9, 0.96)');
      voidG.addColorStop(0.86, `rgba(246, 98, 188, ${(bh * 0.88).toFixed(3)})`);
      voidG.addColorStop(1.0, 'rgba(246, 98, 188, 0.0)');
      ctx.fillStyle = voidG;
      ctx.beginPath();
      ctx.arc(bhNode.sx, bhNode.sy, voidR * 1.35, 0, Math.PI * 2);
      ctx.fill();

      ctx.globalCompositeOperation = 'lighter';
      ctx.strokeStyle = `rgba(255, 234, 248, ${(bh * 0.96).toFixed(3)})`;
      ctx.lineWidth = Math.max(1.5, 2.4 * p);
      ctx.beginPath();
      ctx.arc(bhNode.sx, bhNode.sy, voidR * 1.03, 0, Math.PI * 2);
      ctx.stroke();

      for (let arc = 0; arc < 3; arc++) {
        const startA = simTime * (2.6 + arc * 0.7) + arc * ((Math.PI * 2) / 3);
        ctx.strokeStyle =
          arc === 0
            ? `rgba(255, 118, 208, ${(bh * 0.88).toFixed(3)})`
            : arc === 1
              ? `rgba(246, 212, 134, ${(bh * 0.82).toFixed(3)})`
              : `rgba(112, 224, 255, ${(bh * 0.76).toFixed(3)})`;
        ctx.lineWidth = Math.max(1.2, 2.0 * p);
        ctx.beginPath();
        ctx.arc(bhNode.sx, bhNode.sy, voidR * (1.24 + arc * 0.22), startA, startA + 1.55);
        ctx.stroke();
      }
    }

    ctx.restore();
  }

  function drawEdges() {
    ctx.save();
    ctx.lineCap = 'round';
    for (let i = 0; i < TREE.edges.length; i++) {
      const e = TREE.edges[i];
      const na = TREE.nodes[e.a];
      const nb = TREE.nodes[e.b];
      const avgPersp = (na.persp + nb.persp) * 0.5;
      const depthAlpha = Math.max(0.50, Math.min(1.15, avgPersp));

      const isHighway = e.kind === 'highway' || e.kind === 'keystone';
      const isCore = e.kind === 'core';
      const isFrontier = e.kind === 'frontier';
      const baseAlpha = isCore ? 0.14 : isFrontier ? 0.14 : isHighway ? 0.28 : 0.22;
      const widthScale = isHighway ? 1.45 : isFrontier ? 0.90 : 1.10;

      ctx.strokeStyle = `rgba(198, 168, 112, ${(baseAlpha * depthAlpha).toFixed(3)})`;
      ctx.lineWidth = Math.max(0.75, widthScale * avgPersp);
      ctx.beginPath();
      ctx.moveTo(na.sx, na.sy);
      ctx.lineTo(nb.sx, nb.sy);
      ctx.stroke();
    }
    ctx.restore();

    ctx.save();
    ctx.globalCompositeOperation = 'lighter';
    ctx.lineCap = 'round';

    for (let i = 0; i < TREE.edges.length; i++) {
      const e = TREE.edges[i];
      const na = TREE.nodes[e.a];
      const nb = TREE.nodes[e.b];
      const hoverBoost = Math.max(na.hover, nb.hover);

      const hasAlloc = e.allocLevel > 0.05;
      const hasPink = e.pinkLevel > 0.05;
      if (!hasAlloc && !hasPink && e.hitFlash < 0.06 && hoverBoost < 0.06) continue;

      const avgPersp = (na.persp + nb.persp) * 0.5;
      const isMajor = e.kind === 'highway' || e.kind === 'keystone';
      const shimmer = 0.90 + 0.10 * Math.sin(simTime * 2.2 - (na.rNorm + nb.rNorm) * 2.8);

      let pal;
      let energy;
      if (hasAlloc) {
        pal = PALETTES[e.allocColor] || PALETTES.green;
        energy = Math.min(1.55, e.allocLevel * shimmer + e.hitFlash * 0.9 + hoverBoost * 0.8);
      } else if (hasPink) {
        pal = PALETTES.pink;
        energy = Math.min(1.42, e.pinkLevel * shimmer * 0.94 + e.hitFlash * 0.9 + hoverBoost * 0.8);
      } else {
        pal = PALETTES[e.hitPalette] || PALETTES[e.palette] || PALETTES.gold;
        energy = Math.min(1.2, e.hitFlash * 0.9 + hoverBoost * 0.85);
      }

      ctx.strokeStyle = `rgba(${pal.rgb}, ${(Math.min(0.42, energy * 0.26)).toFixed(3)})`;
      ctx.lineWidth = Math.max(2.8, (isMajor ? 7.6 : 5.6) * avgPersp);
      ctx.beginPath();
      ctx.moveTo(na.sx, na.sy);
      ctx.lineTo(nb.sx, nb.sy);
      ctx.stroke();

      ctx.strokeStyle = `rgba(${pal.rgb}, ${(Math.min(0.98, 0.42 + energy * 0.56)).toFixed(3)})`;
      ctx.lineWidth = Math.max(1.2, (isMajor ? 2.35 : 1.75) * avgPersp);
      ctx.beginPath();
      ctx.moveTo(na.sx, na.sy);
      ctx.lineTo(nb.sx, nb.sy);
      ctx.stroke();
    }
    ctx.restore();
  }

  function drawActiveRunnersAndImpacts() {
    ctx.save();
    ctx.globalCompositeOperation = 'lighter';
    ctx.lineCap = 'round';

    function drawRunnerList(list, forcedPaletteKey) {
      for (let i = 0; i < list.length; i++) {
        const f = list[i];
        if (f.wait > 0) continue;

        const na = TREE.nodes[f.from];
        const nb = TREE.nodes[f.to];
        const pal = PALETTES[forcedPaletteKey || f.branchColor || 'green'] || PALETTES.green;

        const prog = Math.min(1, Math.max(0, f.t));
        const eased = prog < 0.5 ? 2 * prog * prog : 1 - Math.pow(-2 * prog + 2, 2) / 2;
        const hx = na.sx + (nb.sx - na.sx) * eased;
        const hy = na.sy + (nb.sy - na.sy) * eased;
        const pScale = na.persp + (nb.persp - na.persp) * eased;

        ctx.strokeStyle = `rgba(${pal.rgb}, 0.46)`;
        ctx.lineWidth = Math.max(4.4, 9.2 * pScale);
        ctx.beginPath();
        ctx.moveTo(na.sx, na.sy);
        ctx.lineTo(hx, hy);
        ctx.stroke();

        ctx.strokeStyle = pal.core;
        ctx.lineWidth = Math.max(2.0, 3.1 * pScale);
        ctx.beginPath();
        ctx.moveTo(na.sx, na.sy);
        ctx.lineTo(hx, hy);
        ctx.stroke();

        const glowR = 23 * pScale;
        ctx.drawImage(SPRITES[pal.glowKey], hx - glowR, hy - glowR, glowR * 2, glowR * 2);

        ctx.fillStyle = '#FFFFFF';
        ctx.beginPath();
        ctx.arc(hx, hy, Math.max(2.2, 3.3 * pScale), 0, Math.PI * 2);
        ctx.fill();
      }
    }

    drawRunnerList(pinkRunners, 'pink');
    drawRunnerList(greenRunners, null);

    for (let i = 0; i < hitRings.length; i++) {
      const hr = hitRings[i];
      const prog = hr.life / hr.maxLife;
      const alpha = (1 - prog) * (1 - prog) * 0.94;
      const pal = PALETTES[hr.palette] || PALETTES.pink;

      ctx.strokeStyle = `rgba(${pal.rgb}, ${alpha.toFixed(3)})`;
      ctx.lineWidth = Math.max(1.1, (hr.doubleRing ? 2.6 : 1.9) * (1 - prog * 0.45));
      ctx.beginPath();
      for (let s = 0; s <= 32; s++) {
        const a = (s / 32) * Math.PI * 2;
        project3D(hr.wx + Math.cos(a) * hr.radius, hr.wy + Math.sin(a) * hr.radius, hr.wz, tmpPt);
        if (s === 0) ctx.moveTo(tmpPt.sx, tmpPt.sy);
        else ctx.lineTo(tmpPt.sx, tmpPt.sy);
      }
      ctx.stroke();

      if (hr.doubleRing && prog < 0.85) {
        const innerR = hr.radius * 0.62;
        ctx.strokeStyle = `rgba(255, 250, 245, ${(alpha * 0.78).toFixed(3)})`;
        ctx.lineWidth = 1.3;
        ctx.beginPath();
        for (let s = 0; s <= 28; s++) {
          const a = (s / 28) * Math.PI * 2;
          project3D(hr.wx + Math.cos(a) * innerR, hr.wy + Math.sin(a) * innerR, hr.wz, tmpPt);
          if (s === 0) ctx.moveTo(tmpPt.sx, tmpPt.sy);
          else ctx.lineTo(tmpPt.sx, tmpPt.sy);
        }
        ctx.stroke();
      }
    }

    for (let i = 0; i < shockwaves.length; i++) {
      const sw = shockwaves[i];
      const prog = sw.life / sw.maxLife;
      const alpha = (1 - prog) * (1 - prog) * 0.86;
      const pal = PALETTES[sw.palette] || PALETTES.pink;

      ctx.strokeStyle = `rgba(${pal.rgb}, ${alpha.toFixed(3)})`;
      ctx.lineWidth = 2.8 * (1 - prog * 0.55);
      ctx.beginPath();
      for (let s = 0; s <= 56; s++) {
        const a = (s / 56) * Math.PI * 2;
        project3D(sw.wx + Math.cos(a) * sw.radius, sw.wy + Math.sin(a) * sw.radius, sw.wz, tmpPt);
        if (s === 0) ctx.moveTo(tmpPt.sx, tmpPt.sy);
        else ctx.lineTo(tmpPt.sx, tmpPt.sy);
      }
      ctx.stroke();
    }

    ctx.restore();
  }

  function drawSkillNodeLightBeams() {
    ctx.save();
    ctx.globalCompositeOperation = 'lighter';

    for (let i = 0; i < TREE.nodes.length; i++) {
      const n = TREE.nodes[i];
      if (n.beamEnergy < 0.08) continue;
      if (n.sx < -90 || n.sx > width + 90 || n.sy < -260 || n.sy > height + 90) continue;

      const pal = PALETTES[n.beamPalette] || PALETTES.pink;
      const sprite = SPRITES[pal.beamKey] || SPRITES.beamGold;
      const pulse = 0.90 + 0.10 * Math.sin(simTime * 3.1 + n.phase);
      const e = Math.min(1.6, n.beamEnergy * pulse);

      const isKeystone = n.type === 'keystone';
      const isNotable = n.type === 'notable';
      const isStart = n.type === 'start';

      const beamH = (isKeystone ? 390 : isStart ? 310 : isNotable ? 265 : 210) * n.persp * (0.76 + e * 0.34);
      const beamW = (isKeystone ? 92 : isStart ? 78 : isNotable ? 64 : 50) * n.persp * (0.78 + e * 0.26);

      project3D(n.x, n.y, n.z + 120, tmpPt2);
      const dx = tmpPt2.sx - n.sx;
      const dy = tmpPt2.sy - n.sy;
      const normalAngle = Math.atan2(dy, dx);
      const skyAngle = -Math.PI / 2;
      let diff = normalAngle - skyAngle;
      while (diff > Math.PI) diff -= Math.PI * 2;
      while (diff < -Math.PI) diff += Math.PI * 2;
      const finalAngle = skyAngle + diff * 0.24;

      ctx.save();
      ctx.translate(n.sx, n.sy);
      ctx.rotate(finalAngle + Math.PI / 2);
      ctx.globalAlpha = Math.min(1.0, e * (isKeystone ? 0.94 : isNotable ? 0.84 : 0.74));
      ctx.drawImage(sprite, -beamW * 0.5, -beamH + 16 * n.persp, beamW, beamH);
      ctx.restore();

      const flareW = (isKeystone ? 72 : isNotable ? 48 : 34) * n.persp * (0.70 + e * 0.42);
      ctx.strokeStyle = `rgba(${pal.rgb}, ${(Math.min(0.95, e * 0.74)).toFixed(3)})`;
      ctx.lineWidth = Math.max(1.4, (isKeystone ? 2.6 : 1.9) * n.persp);
      ctx.beginPath();
      ctx.moveTo(n.sx - flareW, n.sy);
      ctx.lineTo(n.sx + flareW, n.sy);
      ctx.stroke();

      ctx.strokeStyle = `rgba(255, 255, 255, ${(Math.min(0.95, e * 0.72)).toFixed(3)})`;
      ctx.lineWidth = Math.max(0.9, 1.3 * n.persp);
      ctx.beginPath();
      ctx.moveTo(n.sx - flareW * 0.55, n.sy);
      ctx.lineTo(n.sx + flareW * 0.55, n.sy);
      ctx.stroke();
    }

    for (let i = 0; i < beamSparks.length; i++) {
      const sp = beamSparks[i];
      const prog = sp.life / sp.maxLife;
      const alpha = Math.sin(prog * Math.PI) * 0.92;
      project3D(sp.wx, sp.wy, sp.wz, tmpPt);
      const rad = Math.max(0.8, sp.size * tmpPt.persp * (1 - prog * 0.4));
      ctx.fillStyle = `rgba(${sp.rgb}, ${alpha.toFixed(3)})`;
      ctx.beginPath();
      ctx.arc(tmpPt.sx, tmpPt.sy, rad, 0, Math.PI * 2);
      ctx.fill();
    }

    ctx.restore();
  }

  function drawOctagonPath(cx, cy, r, rotOffset) {
    ctx.beginPath();
    for (let i = 0; i < 8; i++) {
      const a = rotOffset + (i * Math.PI) / 4;
      const x = cx + Math.cos(a) * r;
      const y = cy + Math.sin(a) * r;
      if (i === 0) ctx.moveTo(x, y);
      else ctx.lineTo(x, y);
    }
    ctx.closePath();
  }

  function drawDiamondPath(cx, cy, r) {
    ctx.beginPath();
    ctx.moveTo(cx, cy - r);
    ctx.lineTo(cx + r, cy);
    ctx.lineTo(cx, cy + r);
    ctx.lineTo(cx - r, cy);
    ctx.closePath();
  }

  function getActiveNodePaletteAndEnergy(n) {
    const breathe = 0.90 + 0.10 * Math.sin(simTime * 2.2 + n.phase);
    if (n.allocLevel > 0.08) {
      const pal = PALETTES[n.allocColor] || PALETTES.green;
      const energy = Math.min(1.9, n.allocLevel * breathe + n.hitFlash * 1.25 + n.hover * 0.95);
      return { pal, energy, isLit: true };
    }
    if (n.pinkLevel > 0.08) {
      const pal = PALETTES.pink;
      const energy = Math.min(1.6, n.pinkLevel * breathe * 0.95 + n.hitFlash * 1.2 + n.hover * 0.95);
      return { pal, energy, isLit: true };
    }
    const pal = PALETTES[n.hitFlash > 0.1 ? n.hitPalette : n.palette] || PALETTES.gold;
    const energy = Math.min(1.4, n.hitFlash * 1.15 + n.hover * 0.95);
    return { pal, energy, isLit: energy > 0.20 };
  }

  /* ------------------------------------------------------------------------
     RENDER ALL PASSIVE NODES WITH REAL POE 2 1.0 ICON ART CLIPPED IN BEZELS!
     ------------------------------------------------------------------------ */
  function drawNodes() {
    const ordered = TREE.nodes.slice().sort((a, b) => b.sz - a.sz);

    // Pre-pass: additive starlight glow halos
    ctx.save();
    ctx.globalCompositeOperation = 'lighter';
    for (let i = 0; i < ordered.length; i++) {
      const n = ordered[i];
      const { pal, energy } = getActiveNodePaletteAndEnergy(n);
      if (energy < 0.12) continue;

      const baseHalo =
        n.type === 'keystone'
          ? 60
          : n.type === 'start'
            ? 54
            : n.type === 'notable'
              ? 42
              : n.type === 'socket'
                ? 36
                : 19;
      const haloR = baseHalo * n.persp * (0.85 + energy * 0.36);
      ctx.globalAlpha = Math.min(0.96, energy * (n.type === 'small' ? 0.42 : 0.72));
      ctx.drawImage(SPRITES[pal.glowKey], n.sx - haloR, n.sy - haloR, haloR * 2, haloR * 2);
    }
    ctx.restore();

    // Main pass: real PoE 2 1.0 icons clipped cleanly inside ornate bezels!
    ctx.save();
    for (let i = 0; i < ordered.length; i++) {
      const n = ordered[i];
      if (n.sx < -60 || n.sx > width + 60 || n.sy < -60 || n.sy > height + 60) continue;
      // Hide active starter crest only while blackhole event horizon fully eclipses it
      if (n.id === activeStartId && blackholeIntensity > 0.45 && phase === 'blackhole') continue;

      const { pal, energy, isLit } = getActiveNodePaletteAndEnergy(n);
      const sectorPal = PALETTES[n.palette] || PALETTES.gold;
      const p = n.persp;
      const hitPop = 1 + n.hitFlash * 0.24;

      if (n.type === 'core') {
        // Subtle central PoE 2 Origin Astrolabe hub (decorative center compass)
        const r = Math.max(9.0, 15.0 * p);
        ctx.fillStyle = '#090B11';
        ctx.beginPath();
        ctx.arc(n.sx, n.sy, r, 0, Math.PI * 2);
        ctx.fill();
        ctx.save();
        ctx.beginPath();
        ctx.arc(n.sx, n.sy, r * 0.86, 0, Math.PI * 2);
        ctx.clip();
        drawAtlasIcon(n.iconIdx, n.sx, n.sy, r * 1.9, 0.42);
        ctx.restore();
        ctx.strokeStyle = 'rgba(218, 186, 122, 0.46)';
        ctx.lineWidth = Math.max(1.2, 1.8 * p);
        ctx.beginPath();
        ctx.arc(n.sx, n.sy, r, 0, Math.PI * 2);
        ctx.stroke();
        ctx.strokeStyle = 'rgba(218, 186, 122, 0.24)';
        ctx.lineWidth = Math.max(0.8, 1.0 * p);
        ctx.beginPath();
        ctx.arc(n.sx, n.sy, r * 1.48, 0, Math.PI * 2);
        ctx.stroke();
      } else if (n.type === 'keystone') {
        // Ornate Octagonal PoE 2 1.0 Keystone Frame + Real Keystone Artwork!
        const r = Math.max(13.0, 21.0 * p * hitPop);
        const rot = Math.PI / 8;

        drawOctagonPath(n.sx, n.sy, r * 1.30, rot);
        ctx.strokeStyle = isLit
          ? `rgba(${pal.rgb}, ${(0.58 + Math.min(0.40, energy * 0.34)).toFixed(3)})`
          : `rgba(${sectorPal.rgb}, 0.42)`;
        ctx.lineWidth = Math.max(1.0, 1.45 * p);
        ctx.stroke();

        drawOctagonPath(n.sx, n.sy, r, rot);
        ctx.fillStyle = '#090B12';
        ctx.fill();

        ctx.save();
        drawOctagonPath(n.sx, n.sy, r * 0.92, rot);
        ctx.clip();
        drawAtlasIcon(n.iconIdx, n.sx, n.sy, r * 2.04, isLit ? 1.0 : 0.58);
        if (isLit && n.pinkLevel > 0.3 && n.allocLevel < 0.3) {
          ctx.fillStyle = 'rgba(246, 98, 188, 0.16)';
          ctx.fillRect(n.sx - r, n.sy - r, r * 2, r * 2);
        } else if (!isLit) {
          ctx.fillStyle = 'rgba(8, 10, 16, 0.28)';
          ctx.fillRect(n.sx - r, n.sy - r, r * 2, r * 2);
        }
        ctx.restore();

        drawOctagonPath(n.sx, n.sy, r, rot);
        ctx.strokeStyle = isLit
          ? (n.hitFlash > 0.35 ? '#FFFFFF' : pal.bright)
          : `rgba(${sectorPal.rgb}, 0.72)`;
        ctx.lineWidth = Math.max(1.7, 2.5 * p);
        ctx.stroke();
      } else if (n.type === 'start') {
        // Grand Circular Class-Start Medallion + Real Class Crest Artwork!
        const isActiveStart = n.id === activeStartId;
        const r = Math.max(11.5, (isActiveStart ? 20.5 : 16.0) * p * hitPop);

        ctx.beginPath();
        ctx.arc(n.sx, n.sy, r * 1.32, 0, Math.PI * 2);
        ctx.strokeStyle = isLit
          ? `rgba(${pal.rgb}, ${(0.58 + Math.min(0.40, energy * 0.35)).toFixed(3)})`
          : `rgba(${sectorPal.rgb}, 0.38)`;
        ctx.lineWidth = Math.max(1.0, (isActiveStart ? 1.55 : 1.15) * p);
        ctx.stroke();

        ctx.beginPath();
        ctx.arc(n.sx, n.sy, r, 0, Math.PI * 2);
        ctx.fillStyle = '#090B12';
        ctx.fill();

        ctx.save();
        ctx.beginPath();
        ctx.arc(n.sx, n.sy, r * 0.92, 0, Math.PI * 2);
        ctx.clip();
        drawAtlasIcon(n.iconIdx, n.sx, n.sy, r * 2.02, isLit ? 1.0 : 0.56);
        if (isLit && n.pinkLevel > 0.3 && n.allocLevel < 0.3) {
          ctx.fillStyle = 'rgba(246, 98, 188, 0.15)';
          ctx.fillRect(n.sx - r, n.sy - r, r * 2, r * 2);
        }
        ctx.restore();

        ctx.beginPath();
        ctx.arc(n.sx, n.sy, r, 0, Math.PI * 2);
        ctx.strokeStyle = isLit
          ? (n.hitFlash > 0.35 ? '#FFFFFF' : pal.bright)
          : `rgba(${sectorPal.rgb}, 0.68)`;
        ctx.lineWidth = Math.max(1.6, (isActiveStart ? 2.6 : 1.8) * p);
        ctx.stroke();
      } else if (n.type === 'notable') {
        // Ornate Circular Notable Bezel + Real PoE 2 1.0 Notable Icon!
        const r = Math.max(9.2, 15.0 * p * hitPop);

        ctx.beginPath();
        ctx.arc(n.sx, n.sy, r * 1.28, 0, Math.PI * 2);
        ctx.strokeStyle = isLit
          ? `rgba(${pal.rgb}, ${(0.50 + Math.min(0.45, energy * 0.38)).toFixed(3)})`
          : `rgba(${sectorPal.rgb}, 0.36)`;
        ctx.lineWidth = Math.max(0.9, 1.2 * p);
        ctx.stroke();

        ctx.beginPath();
        ctx.arc(n.sx, n.sy, r, 0, Math.PI * 2);
        ctx.fillStyle = '#090B12';
        ctx.fill();

        ctx.save();
        ctx.beginPath();
        ctx.arc(n.sx, n.sy, r * 0.90, 0, Math.PI * 2);
        ctx.clip();
        drawAtlasIcon(n.iconIdx, n.sx, n.sy, r * 2.0, isLit ? 0.98 : 0.56);
        if (isLit && n.pinkLevel > 0.3 && n.allocLevel < 0.3) {
          ctx.fillStyle = 'rgba(246, 98, 188, 0.16)';
          ctx.fillRect(n.sx - r, n.sy - r, r * 2, r * 2);
        }
        ctx.restore();

        ctx.beginPath();
        ctx.arc(n.sx, n.sy, r, 0, Math.PI * 2);
        ctx.strokeStyle = isLit
          ? (n.hitFlash > 0.35 ? '#FFFFFF' : pal.bright)
          : `rgba(${sectorPal.rgb}, 0.66)`;
        ctx.lineWidth = Math.max(1.4, 2.1 * p);
        ctx.stroke();
      } else if (n.type === 'socket') {
        // Diamond Jewel Socket + Real PoE 2 1.0 Jewel Socket Icon!
        const r = Math.max(8.5, 13.8 * p * hitPop);
        drawDiamondPath(n.sx, n.sy, r);
        ctx.fillStyle = '#090C14';
        ctx.fill();

        ctx.save();
        drawDiamondPath(n.sx, n.sy, r * 0.88);
        ctx.clip();
        drawAtlasIcon(n.iconIdx, n.sx, n.sy, r * 1.92, isLit ? 0.98 : 0.56);
        ctx.restore();

        drawDiamondPath(n.sx, n.sy, r);
        ctx.strokeStyle = isLit
          ? (n.hitFlash > 0.35 ? '#FFFFFF' : pal.bright)
          : `rgba(${sectorPal.rgb}, 0.68)`;
        ctx.lineWidth = Math.max(1.4, 2.0 * p);
        ctx.stroke();
      } else {
        // Small & Highway Travel Nodes — render real +Str/+Dex/+Int/Passive icons!
        const isJunction = n.type === 'highway';
        const r = Math.max(4.0, (isJunction ? 8.8 : 6.5) * p * hitPop);

        ctx.beginPath();
        ctx.arc(n.sx, n.sy, r, 0, Math.PI * 2);
        ctx.fillStyle = '#0A0C13';
        ctx.fill();

        if (r >= 4.2 && iconAtlasReady) {
          ctx.save();
          ctx.beginPath();
          ctx.arc(n.sx, n.sy, r * 0.88, 0, Math.PI * 2);
          ctx.clip();
          drawAtlasIcon(n.iconIdx, n.sx, n.sy, r * 1.98, isLit ? 0.95 : 0.48);
          if (isLit && n.pinkLevel > 0.3 && n.allocLevel < 0.3) {
            ctx.fillStyle = 'rgba(246, 98, 188, 0.20)';
            ctx.fillRect(n.sx - r, n.sy - r, r * 2, r * 2);
          }
          ctx.restore();
        } else if (isLit) {
          ctx.beginPath();
          ctx.arc(n.sx, n.sy, r * 0.56, 0, Math.PI * 2);
          ctx.fillStyle = n.hitFlash > 0.4 ? '#FFFFFF' : pal.core;
          ctx.fill();
        }

        ctx.beginPath();
        ctx.arc(n.sx, n.sy, r, 0, Math.PI * 2);
        ctx.strokeStyle = isLit
          ? n.hitFlash > 0.4
            ? '#FFFFFF'
            : `rgba(${pal.rgb}, ${(0.82 + Math.min(0.18, energy * 0.18)).toFixed(3)})`
          : 'rgba(204, 174, 118, 0.52)';
        ctx.lineWidth = Math.max(1.0, (isJunction ? 1.65 : 1.25) * p);
        ctx.stroke();
      }
    }
    ctx.restore();
  }

  function renderProjectedScene(dt) {
    const starter = TREE.nodes[activeStartId];
    for (let i = 0; i < TREE.nodes.length; i++) {
      const n = TREE.nodes[i];
      const waveExpand = 1 + Math.sin(simTime * 0.54 - n.rNorm * 3.0) * 0.007;
      let wx = n.x * waveExpand;
      let wy = n.y * waveExpand;
      if (blackholeIntensity > 0.02 && n.id !== activeStartId) {
        const dx = wx - starter.x;
        const dy = wy - starter.y;
        const dist = Math.hypot(dx, dy);
        const pull = blackholeIntensity * 0.11 * Math.exp(-dist / 360);
        wx -= dx * pull;
        wy -= dy * pull;
      }
      project3D(wx, wy, n.z, n);
    }

    if (pointerActive && dt > 0) {
      let bestDistSq = 120 * 120;
      let nearest = null;
      for (let i = 0; i < TREE.nodes.length; i++) {
        const n = TREE.nodes[i];
        const dx = n.sx - pointerX;
        const dy = n.sy - pointerY;
        const d2 = dx * dx + dy * dy;
        if (d2 < bestDistSq) {
          bestDistSq = d2;
          nearest = n;
        }
      }
      if (nearest) {
        nearest.hover = Math.min(1.15, nearest.hover + dt * 5.2);
        const links = TREE.adj.get(nearest.id) || [];
        for (let i = 0; i < links.length; i++) {
          TREE.nodes[links[i].to].hover = Math.min(0.8, TREE.nodes[links[i].to].hover + dt * 3.0);
        }
      }
    }

    drawNebulaBackdrop();
    drawStarfield();
    drawAstrolabeRings();
    drawMasteryWheelRings();
    drawEdges();
    drawActiveRunnersAndImpacts();
    drawNodes();
    drawSkillNodeLightBeams();
    drawBlackholeVFX();
  }

  function renderFrame(dt) {
    if (dt > 0) stepSimulation(dt);

    ctx.save();
    ctx.scale(dpr, dpr);
    ctx.clearRect(0, 0, width, height);

    const isUltraTall = height > Math.max(1500, width * 2.25);
    if (isUltraTall) {
      const bandH = width < 768 ? 1040 : 1440;
      const bands = Math.max(2, Math.ceil(height / bandH));
      for (let b = 0; b < bands; b++) {
        const yTop = b * bandH;
        ctx.save();
        if (b > 0) ctx.globalAlpha = 0.80;
        configureCamera(bandH, yTop, b * 0.28);
        renderProjectedScene(b === 0 ? dt : 0);
        ctx.restore();
      }
    } else {
      configureCamera(height, 0, 0);
      renderProjectedScene(dt);
    }

    ctx.restore();
  }

  /* ------------------------------------------------------------------------
     ANIMATION LOOP & INTERACTIVE TRIGGERS
     ------------------------------------------------------------------------ */
  function tick(ts) {
    if (isPaused || isTabHidden) {
      rafId = null;
      return;
    }
    if (!lastTs) lastTs = ts;
    const dt = Math.min((ts - lastTs) / 1000, 0.05);
    lastTs = ts;

    renderFrame(dt);
    rafId = requestAnimationFrame(tick);
  }

  function startLoop() {
    if (isPaused || isTabHidden || rafId !== null) return;
    lastTs = 0;
    rafId = requestAnimationFrame(tick);
  }

  function stopLoop() {
    if (rafId !== null) {
      cancelAnimationFrame(rafId);
      rafId = null;
    }
  }

  function triggerAllocationShockwave(clientX, clientY) {
    const starter = TREE.nodes[activeStartId];
    // Clicking on the active Starter Node triggers a brand-new class Blackhole Mock Build Import!
    if (Math.hypot(starter.sx - clientX, starter.sy - clientY) < 46) {
      startBlackholeImport(false);
      if (isPaused) renderFrame(0);
      return;
    }

    let bestDistSq = Infinity;
    let nearest = null;
    for (let i = 0; i < TREE.nodes.length; i++) {
      const n = TREE.nodes[i];
      const dx = n.sx - clientX;
      const dy = n.sy - clientY;
      const d2 = dx * dx + dy * dy;
      if (d2 < bestDistSq) {
        bestDistSq = d2;
        nearest = n;
      }
    }
    if (!nearest) return;

    const palKey = nearest.allocLevel > 0.3 ? nearest.allocColor : nearest.pinkLevel > 0.3 ? 'green' : 'pink';
    nearest.allocLevel = 1.0;
    nearest.allocColor = palKey;
    nearest.hitFlash = 1.4;
    nearest.hitPalette = palKey;
    spawnHitRing(nearest, palKey, 1.45);
    triggerNodeLightBeam(nearest, palKey, true);

    shockwaves.push({
      wx: nearest.x,
      wy: nearest.y,
      wz: nearest.z,
      radius: 10,
      speed: 360,
      life: 0,
      maxLife: 0.95,
      palette: palKey
    });

    if (isPaused) renderFrame(0);
  }

  window.addEventListener(
    'pointermove',
    (e) => {
      pointerActive = true;
      pointerX = e.clientX;
      pointerY = e.clientY;
      targetMouseX = (e.clientX / Math.max(1, width) - 0.5) * 2;
      targetMouseY = (e.clientY / Math.max(1, height) - 0.5) * 2;
    },
    { passive: true }
  );

  window.addEventListener(
    'pointerleave',
    () => {
      pointerActive = false;
      targetMouseX = 0;
      targetMouseY = 0;
    },
    { passive: true }
  );

  window.addEventListener('click', (e) => {
    if (e.defaultPrevented) return;
    const interactive = e.target.closest(
      'a, button, input, textarea, select, label, [role="tab"], [role="button"], .app-window, .wb-shell, .overlay-stage, .surface-viewer, .source-block'
    );
    if (interactive) return;
    triggerAllocationShockwave(e.clientX, e.clientY);
  });

  document.addEventListener('visibilitychange', () => {
    isTabHidden = document.hidden;
    if (isTabHidden) stopLoop();
    else startLoop();
  });

  let resizeTimer = null;
  window.addEventListener(
    'resize',
    () => {
      if (resizeTimer) clearTimeout(resizeTimer);
      resizeTimer = window.setTimeout(resize, 60);
    },
    { passive: true }
  );

  const motionToggleBtn = document.getElementById('galaxy-motion-toggle');
  function syncMotionButton() {
    if (!motionToggleBtn) return;
    motionToggleBtn.textContent = isPaused ? 'Motion: Paused' : 'Motion: On';
    motionToggleBtn.setAttribute('aria-pressed', String(!isPaused));
  }

  if (motionToggleBtn) {
    motionToggleBtn.addEventListener('click', () => {
      isPaused = !isPaused;
      syncMotionButton();
      if (isPaused) {
        stopLoop();
        renderFrame(0);
      } else {
        startLoop();
      }
    });
  }

  function advanceToTargetSeconds(sec) {
    const step = 0.04;
    const count = Math.floor(sec / step);
    for (let i = 0; i < count; i++) stepSimulation(step);
  }

  window.OMEN_GALAXY = {
    pause() {
      isPaused = true;
      syncMotionButton();
      stopLoop();
    },
    resume() {
      isPaused = false;
      syncMotionButton();
      startLoop();
    },
    shockwave(x, y) {
      triggerAllocationShockwave(x, y);
    },
    triggerImport() {
      startBlackholeImport(false);
      if (isPaused) renderFrame(0);
    },
    restartWave() {
      startBlackholeImport(false);
      if (isPaused) renderFrame(0);
    },
    fastForward(seconds) {
      advanceToTargetSeconds(seconds);
      renderFrame(0);
    },
    getState() {
      return {
        phase,
        archetype: currentArchetype.name,
        starterArm: currentArchetype.startArm,
        camZoomMult: Number(camZoomMult.toFixed(2)),
        iconAtlasReady,
        blackholeIntensity: Number(blackholeIntensity.toFixed(2)),
        planNodes: planNodeIds.length,
        pinkCompletedCount,
        greenCompletedCount,
        activePinkRunners: pinkRunners.length,
        activeGreenRunners: greenRunners.length
      };
    },
    nodeCount: TREE.nodes.length,
    edgeCount: TREE.edges.length,
    wheelCount: TREE.wheels.length
  };

  /* ------------------------------------------------------------------------
     BOOT
     ------------------------------------------------------------------------ */
  resize();
  syncMotionButton();
  startBlackholeImport(true);

  const phaseParam = params.get('phase');
  if (phaseParam === 'blackhole') {
    advanceToTargetSeconds(1.35);
    renderFrame(0);
  } else if (phaseParam === 'pink') {
    advanceToTargetSeconds(4.35);
    renderFrame(0);
  } else if (phaseParam === 'chase') {
    advanceToTargetSeconds(9.2);
    renderFrame(0);
  } else if (phaseParam === 'complete') {
    advanceToTargetSeconds(17.5);
    renderFrame(0);
  } else if (prefersReducedMotion || params.get('static_bg') === '1') {
    advanceToTargetSeconds(9.2);
    renderFrame(0);
  } else {
    advanceToTargetSeconds(0.45);
    renderFrame(0.016);
    startLoop();
  }
})();
