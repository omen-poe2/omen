/* ==========================================================================
   OMEN — 3D Expanding Path of Exile 2 Passive Skill Tree Galaxy
   HiDPI 60fps Canvas2D 3D perspective renderer with authentic PoE 2 topology:
   - Central Origin Medallion + 6 Class-Start Hexagonal Anchors
   - 6 Spiral Highway Spines + 2 Concentric Inter-Arm Travel Rings
   - 18 Circular Notable Wheels (with interior mastery rings) + 6 Side Arcs
   - 6 Diamond Jewel Sockets + 6 Ornate Outer Rim Keystones
   - Starts cleanly from the Central Origin Medallion and visibly walks
     outward step-by-step hitting connected nodes with luminous beam filaments,
     impact flashes, and expanding rings.
   - Completely decoupled from page scrolling (ZERO scroll reaction).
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
     PALETTE CONSTANTS (Solar Antique Brass, Glacial Cyan, Scoped Power Orchid)
     ------------------------------------------------------------------------ */
  const PALETTES = {
    gold: {
      core: '#FFF4D4',
      bright: '#F5D692',
      mid: '#C8A86B',
      rgb: '234, 200, 130',
      glowKey: 'gold'
    },
    cyan: {
      core: '#E8FBFF',
      bright: '#9AE6FF',
      mid: '#6AB8D4',
      rgb: '122, 208, 238',
      glowKey: 'cyan'
    },
    orchid: {
      core: '#FAE8FF',
      bright: '#E0A6FF',
      mid: '#B874E6',
      rgb: '192, 126, 238',
      glowKey: 'orchid'
    }
  };

  /* ------------------------------------------------------------------------
     PRE-BAKED OFFSCREEN GLOW & NEBULA SPRITES (Zero per-frame gradient churn)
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

  const SPRITES = {
    gold: makeRadialSprite(96, [
      [0.0, 'rgba(255, 246, 218, 0.96)'],
      [0.18, 'rgba(242, 208, 136, 0.64)'],
      [0.45, 'rgba(200, 168, 107, 0.22)'],
      [0.75, 'rgba(176, 136, 72, 0.06)'],
      [1.0, 'rgba(176, 136, 72, 0.0)']
    ]),
    cyan: makeRadialSprite(96, [
      [0.0, 'rgba(235, 251, 255, 0.96)'],
      [0.18, 'rgba(148, 226, 252, 0.64)'],
      [0.45, 'rgba(106, 184, 212, 0.22)'],
      [0.75, 'rgba(64, 138, 174, 0.06)'],
      [1.0, 'rgba(64, 138, 174, 0.0)']
    ]),
    orchid: makeRadialSprite(96, [
      [0.0, 'rgba(250, 232, 255, 0.96)'],
      [0.18, 'rgba(216, 152, 250, 0.62)'],
      [0.45, 'rgba(184, 116, 230, 0.22)'],
      [0.75, 'rgba(130, 74, 182, 0.06)'],
      [1.0, 'rgba(130, 74, 182, 0.0)']
    ]),
    nebulaGold: makeRadialSprite(256, [
      [0.0, 'rgba(242, 212, 146, 0.34)'],
      [0.24, 'rgba(208, 162, 92, 0.17)'],
      [0.56, 'rgba(128, 92, 48, 0.06)'],
      [1.0, 'rgba(6, 7, 11, 0.0)']
    ]),
    nebulaCyan: makeRadialSprite(256, [
      [0.0, 'rgba(120, 206, 238, 0.26)'],
      [0.28, 'rgba(76, 146, 188, 0.13)'],
      [0.62, 'rgba(34, 72, 108, 0.045)'],
      [1.0, 'rgba(6, 7, 11, 0.0)']
    ]),
    nebulaOrchid: makeRadialSprite(256, [
      [0.0, 'rgba(196, 128, 242, 0.20)'],
      [0.32, 'rgba(138, 82, 192, 0.085)'],
      [0.68, 'rgba(66, 36, 106, 0.03)'],
      [1.0, 'rgba(6, 7, 11, 0.0)']
    ])
  };

  /* ------------------------------------------------------------------------
     AUTHENTIC POE 2 PASSIVE SKILL TREE TOPOLOGY (~301 NODES IN 3D SPACE)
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

  function buildPassiveGalaxy() {
    const nodes = [];
    const edges = [];
    const wheels = [];
    const adj = new Map();

    // Left/bottom arms = Solar Gold; Right/top arms = Glacial Cyan
    const ARM_PALETTE = ['cyan', 'cyan', 'gold', 'gold', 'gold', 'cyan'];
    const ARM_BASE_ANGLES = Array.from({ length: 6 }, (_, i) => i * (Math.PI / 3) - Math.PI / 6);

    function addNode(x, y, z, type, arm, palette, wheelId = -1) {
      const id = nodes.length;
      const r = Math.hypot(x, y);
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
        alloc: type === 'core' ? 1.0 : 0.0,
        hitFlash: type === 'core' ? 0.6 : 0.0,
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
        kind, // 'core' | 'highway' | 'ring' | 'wheel' | 'socket' | 'keystone' | 'frontier'
        palette,
        alloc: 0.0,
        hitFlash: 0.0
      });
      adj.get(a).push({ edgeIdx: idx, to: b, outward });
      adj.get(b).push({ edgeIdx: idx, to: a, outward: !outward });
      return idx;
    }

    // 1. CENTRAL ORIGIN MEDALLION (1 core + 6 class-start hexagon)
    const coreId = addNode(0, 0, 14, 'core', -1, 'gold');
    const startIds = [];
    for (let arm = 0; arm < 6; arm++) {
      const p = spiralCoord(92, ARM_BASE_ANGLES[arm], 0, 8);
      const pal = ARM_PALETTE[arm];
      const sid = addNode(p.x, p.y, p.z, 'start', arm, pal);
      startIds.push(sid);
      addEdge(coreId, sid, 'core', pal);
    }
    for (let arm = 0; arm < 6; arm++) {
      const next = (arm + 1) % 6;
      addEdge(startIds[arm], startIds[next], 'ring', ARM_PALETTE[arm]);
    }

    // 2. SIX RADIATING SPIRAL HIGHWAY SPINES (6 x 7 = 42 nodes)
    const spineRadii = [152, 214, 276, 342, 412, 484, 554];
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

    // 3. TWO CONCENTRIC INTER-ARM TRAVEL RINGS (r = 214 & r = 412 => 36 nodes)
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
      innerRingMidIds.push(buildInterArmArc(arm, next, spines[arm][1], spines[next][1], 214, false));
      outerRingMidIds.push(buildInterArmArc(arm, next, spines[arm][4], spines[next][4], 412, true));
    }

    // 4. AUTHENTIC POE 2 CIRCULAR NOTABLE WHEELS (18 Full Wheels + 6 Side Arcs)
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
        radius: wheelR * 0.54,
        palette: notablePalette,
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
      const notableId = addNode(nx, ny, centerP.z + 8, 'notable', arm, notablePalette, wheelId);
      wheelRecord.notableId = notableId;

      for (const side of [-1, 1]) {
        let prev = entryId;
        for (let step = 1; step <= perSide; step++) {
          const frac = step / (perSide + 1);
          const a = entryAngle + side * frac * Math.PI;
          const sx = centerP.x + Math.cos(a) * wheelR;
          const sy = centerP.y + Math.sin(a) * wheelR;
          const sz = centerP.z + 3 + Math.sin(frac * Math.PI) * 3;
          const nodePal = step === perSide && notablePalette === 'orchid' ? 'orchid' : palette;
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
        centerR: 162,
        centerAngle: ARM_BASE_ANGLES[arm] + Math.PI / 6,
        wheelR: 26,
        perSide: 2,
        outwardDir: -1,
        arm,
        palette: ARM_PALETTE[arm]
      });
    }

    // 4b. 6 Mid-Ring Major Notable Wheels (Arm 5 & Arm 0 carry signature PoB2 Power Orchid crowns)
    for (let arm = 0; arm < 6; arm++) {
      const pal = ARM_PALETTE[arm];
      addNotableWheel({
        anchorId: innerRingMidIds[arm],
        centerR: 312,
        centerAngle: ARM_BASE_ANGLES[arm] + Math.PI / 6,
        wheelR: 40,
        perSide: 3,
        outwardDir: 1,
        arm,
        palette: pal,
        notablePalette: arm === 5 || arm === 0 ? 'orchid' : pal
      });
    }

    // 4c. 6 Outer Rim Grand Notable Wheels
    for (let arm = 0; arm < 6; arm++) {
      const pal = ARM_PALETTE[arm];
      addNotableWheel({
        anchorId: outerRingMidIds[arm],
        centerR: 496,
        centerAngle: ARM_BASE_ANGLES[arm] + Math.PI / 6,
        wheelR: 46,
        perSide: 3,
        outwardDir: 1,
        arm,
        palette: pal,
        notablePalette: arm === 1 ? 'orchid' : pal
      });
    }

    // 4d. 6 Mid-Outer Highway Crescent Side Clusters
    for (let arm = 0; arm < 6; arm++) {
      const pal = ARM_PALETTE[arm];
      const sideSign = arm % 2 === 0 ? 1 : -1;
      let prev = spines[arm][3];
      for (let s = 1; s <= 4; s++) {
        const r = 344 + s * 22;
        const aOff = sideSign * (0.08 + s * 0.048);
        const p = spiralCoord(r, ARM_BASE_ANGLES[arm], aOff, s === 4 ? 6 : 1);
        const isEnd = s === 4;
        const nPal = isEnd && arm === 0 ? 'orchid' : pal;
        const nid = addNode(p.x, p.y, p.z, isEnd ? 'notable' : 'small', arm, nPal);
        addEdge(prev, nid, 'wheel', nPal);
        prev = nid;
      }
    }

    // 5. SIX DIAMOND JEWEL SOCKETS
    for (let arm = 0; arm < 6; arm++) {
      const pal = ARM_PALETTE[arm];
      const useOuter = arm % 2 === 1;
      const anchor = spines[arm][useOuter ? 4 : 2];
      const rStub = useOuter ? 444 : 292;
      const rSock = useOuter ? 474 : 316;
      const sideOff = useOuter ? -0.105 : 0.115;

      const pStub = spiralCoord(rStub, ARM_BASE_ANGLES[arm], sideOff * 0.55, 3);
      const stubId = addNode(pStub.x, pStub.y, pStub.z, 'small', arm, pal);
      addEdge(anchor, stubId, 'socket', pal);

      const pSock = spiralCoord(rSock, ARM_BASE_ANGLES[arm], sideOff, 9);
      const sockId = addNode(pSock.x, pSock.y, pSock.z, 'socket', arm, pal);
      addEdge(stubId, sockId, 'socket', pal);
    }

    // 6. SIX ORNATE OUTER RIM KEYSTONES
    for (let arm = 0; arm < 6; arm++) {
      const pal = arm === 0 || arm === 5 ? 'orchid' : ARM_PALETTE[arm];
      const anchor = spines[arm][6];
      const flare = (arm % 2 === 0 ? 1 : -1) * 0.065;

      const pBridge = spiralCoord(590, ARM_BASE_ANGLES[arm], flare * 0.5, 6);
      const bridgeId = addNode(pBridge.x, pBridge.y, pBridge.z, 'small', arm, pal);
      addEdge(anchor, bridgeId, 'keystone', pal);

      const pKey = spiralCoord(622, ARM_BASE_ANGLES[arm], flare, 14);
      const keyId = addNode(pKey.x, pKey.y, pKey.z, 'keystone', arm, pal);
      addEdge(bridgeId, keyId, 'keystone', pal);
    }

    // 7. SIX COSMIC GALACTIC FRONTIER FILAMENTS
    for (let arm = 0; arm < 6; arm++) {
      const pal = ARM_PALETTE[arm];
      let prev = spines[arm][5];
      const tailSign = arm % 2 === 0 ? -1 : 1;
      for (let s = 1; s <= 6; s++) {
        const r = 532 + s * 42;
        const aOff = tailSign * (0.11 + s * 0.058);
        const p = spiralCoord(r, ARM_BASE_ANGLES[arm], aOff, -s * 5);
        const nid = addNode(p.x, p.y, p.z, 'small', arm, pal);
        addEdge(prev, nid, 'frontier', pal);
        prev = nid;
      }
    }

    return { nodes, edges, wheels, adj, coreId, startIds };
  }

  const TREE = buildPassiveGalaxy();

  /* ------------------------------------------------------------------------
     340 3D DEPTH-PARALLAX BACKGROUND STARS + 240 SPIRAL GALAXY DUST MOTES
     ------------------------------------------------------------------------ */
  const STAR_COUNT = 340;
  const stars = Array.from({ length: STAR_COUNT }, () => {
    const angle = rng() * Math.PI * 2;
    const radius = 50 + Math.pow(rng(), 0.72) * 1240;
    const z = (rng() - 0.5) * 920;
    const tintRoll = rng();
    const color =
      tintRoll < 0.44
        ? '244, 238, 226'
        : tintRoll < 0.74
          ? '238, 206, 144'
          : tintRoll < 0.93
            ? '158, 228, 255'
            : '216, 158, 255';
    return {
      angle,
      radius,
      z,
      speed: 7 + rng() * 16,
      size: 0.65 + Math.pow(rng(), 2.1) * 2.1,
      alpha: 0.28 + rng() * 0.66,
      twinkleSpeed: 0.8 + rng() * 2.2,
      phase: rng() * Math.PI * 2,
      heroGlint: rng() < 0.10,
      color
    };
  });

  const DUST_COUNT = 240;
  const ARM_DUST_COLORS = [
    '142, 220, 248',
    '132, 214, 244',
    '238, 206, 142',
    '242, 212, 148',
    '236, 202, 138',
    '186, 142, 238'
  ];
  const spiralDust = Array.from({ length: DUST_COUNT }, (_, idx) => {
    const arm = idx % 6;
    const baseAngle = arm * (Math.PI / 3) - Math.PI / 6;
    const radius = 75 + Math.pow(rng(), 0.82) * 680;
    const spread = (rng() - 0.5) * (0.28 + (radius / 750) * 0.36);
    const zOff = (rng() - 0.5) * 64;
    return {
      arm,
      baseAngle,
      radius,
      spread,
      zOff,
      speed: 5 + rng() * 11,
      size: 0.7 + rng() * 1.4,
      alpha: 0.20 + rng() * 0.48,
      phase: rng() * Math.PI * 2,
      color: ARM_DUST_COLORS[arm]
    };
  });

  /* ------------------------------------------------------------------------
     CENTER-OUTWARD STEP-BY-STEP NODE-HITTING ALLOCATION ENGINE
     ------------------------------------------------------------------------ */
  const TARGET_ALLOC_RATIO = 0.60; // ~180 nodes allocated per wave before graceful cool & reset
  const MAX_CONCURRENT_FRONTIERS = 3;

  const frontiers = []; // Active traveling beams walking edge-by-edge
  const hitRings = [];  // Crisp 3D expanding impact rings on each node hit
  const shockwaves = []; // Click-on-void shockwaves

  let wavePhase = 'expanding'; // 'expanding' | 'holding' | 'cooling'
  let phaseTimer = 0;
  let waveCycle = 0;
  let allocatedNodeCount = 1; // Central origin starts lit

  function spawnHitRing(node, paletteKey, scaleMult = 1.0) {
    const isKeystone = node.type === 'keystone';
    const isNotable = node.type === 'notable' || node.type === 'socket' || node.type === 'core';
    const isMajor = node.type === 'start' || node.type === 'highway';
    const maxR = (isKeystone ? 56 : isNotable ? 38 : isMajor ? 25 : 17) * scaleMult;
    const duration = isKeystone ? 0.92 : isNotable ? 0.72 : isMajor ? 0.56 : 0.46;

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

  function pickNextEdgeFrom(nodeId, preferredPalette, prevNodeId) {
    const links = TREE.adj.get(nodeId) || [];
    const curNode = TREE.nodes[nodeId];
    const candidates = [];

    for (let i = 0; i < links.length; i++) {
      const lk = links[i];
      if (lk.to === prevNodeId) continue;
      const edge = TREE.edges[lk.edgeIdx];
      const nextNode = TREE.nodes[lk.to];

      // Avoid re-treading already-allocated edges or edges already targeted by another frontier
      if (edge.alloc > 0.4) continue;
      let inFlight = false;
      for (let f = 0; f < frontiers.length; f++) {
        if (frontiers[f].edgeIdx === lk.edgeIdx) {
          inFlight = true;
          break;
        }
      }
      if (inFlight) continue;

      const nodeFresh = nextNode.alloc < 0.4;
      // Allow closing a circular wheel loop onto an unallocated notable, skip trivial already-lit loops
      if (!nodeFresh && nextNode.type !== 'notable') continue;

      let score = Math.random() * 2.4;
      if (nodeFresh) score += 4.2;
      if (nextNode.type === 'keystone') score += 7.5;
      else if (nextNode.type === 'notable') score += 6.2;
      else if (nextNode.type === 'socket') score += 5.4;
      else if (nextNode.type === 'highway' || nextNode.type === 'start') score += 3.2;

      // Strongly curve around circular notable wheels once entered!
      if (edge.kind === 'wheel') score += curNode.wheelId >= 0 ? 4.4 : 2.6;
      if (edge.kind === 'highway' || edge.kind === 'core') score += 2.8;
      if (edge.kind === 'ring') score += 1.6;
      if (edge.kind === 'frontier') score += 0.5;

      // Prefer outward progression from central origin
      if (nextNode.r > curNode.r + 6) score += 2.6;
      else if (nextNode.r < curNode.r - 20 && edge.kind !== 'wheel') score -= 1.8;

      if (preferredPalette && nextNode.palette === preferredPalette) score += 1.4;

      candidates.push({ lk, score });
    }

    if (!candidates.length) return null;
    candidates.sort((a, b) => b.score - a.score);
    // Pick top candidate (or slight top-2 variety)
    const pickIdx = candidates.length > 1 && Math.random() < 0.22 ? 1 : 0;
    return candidates[pickIdx].lk;
  }

  function launchFrontierOnLink(fromId, link, preferredPalette, initialDelay = 0, speedMult = 1.0) {
    const edge = TREE.edges[link.edgeIdx];
    const toNode = TREE.nodes[link.to];
    const palette = toNode.palette === 'orchid' ? 'orchid' : edge.palette || preferredPalette || toNode.palette;

    // Hypnotic, readable step speed (~1.45-1.95 edges/sec per active frontier -> ~4-5 node hits/sec total!)
    const baseSpeed =
      edge.kind === 'core'
        ? 1.85
        : edge.kind === 'wheel'
          ? 1.95
          : edge.kind === 'keystone'
            ? 1.45
            : 1.65;

    frontiers.push({
      from: fromId,
      to: link.to,
      edgeIdx: link.edgeIdx,
      t: 0,
      wait: initialDelay,
      speed: baseSpeed * (0.9 + Math.random() * 0.22) * speedMult,
      palette,
      preferredPalette: preferredPalette || palette
    });
  }

  function spawnBranchFromAllocated(preferredPalette = null) {
    // Find already-allocated nodes that still have unallocated outward edges
    const eligible = [];
    for (let i = 0; i < TREE.nodes.length; i++) {
      const n = TREE.nodes[i];
      if (n.alloc < 0.65) continue;
      const nextLink = pickNextEdgeFrom(n.id, preferredPalette || n.palette, -1);
      if (nextLink) {
        // Prefer inner core / class starts / highway junctions so branches grow outward cleanly
        const priority =
          (n.type === 'core' ? 12 : n.type === 'start' ? 9 : n.type === 'highway' ? 7 : 3) -
          n.rNorm * 3.5 +
          Math.random() * 3.0;
        eligible.push({ node: n, link: nextLink, priority });
      }
    }
    if (!eligible.length) return false;
    eligible.sort((a, b) => b.priority - a.priority);
    const chosen = eligible[0];
    launchFrontierOnLink(chosen.node.id, chosen.link, preferredPalette || chosen.node.palette, 0.08);
    return true;
  }

  function startFreshCenterWave() {
    wavePhase = 'expanding';
    phaseTimer = 0;
    waveCycle += 1;
    frontiers.length = 0;

    // Reset all nodes/edges to crisp unallocated brass skeleton, keeping Central Origin ignited
    for (let i = 0; i < TREE.nodes.length; i++) {
      const n = TREE.nodes[i];
      n.alloc = i === TREE.coreId ? 1.0 : 0.0;
      n.hitFlash = i === TREE.coreId ? 1.0 : 0.0;
    }
    for (let i = 0; i < TREE.edges.length; i++) {
      TREE.edges[i].alloc = 0.0;
      TREE.edges[i].hitFlash = 0.0;
    }
    allocatedNodeCount = 1;

    // Crisp opening origin pulse
    spawnHitRing(TREE.nodes[TREE.coreId], 'gold', 1.35);

    // Launch 3 concurrent outward frontiers straight from the Central Origin Medallion!
    // Mix gold & cyan arms (rotating start arms each cycle for fresh build silhouettes)
    const goldArms = [2, 3, 4];
    const cyanArms = [0, 1, 5];
    const g1 = goldArms[waveCycle % goldArms.length];
    const c1 = cyanArms[waveCycle % cyanArms.length];
    const thirdArm = waveCycle % 2 === 0 ? goldArms[(waveCycle + 1) % goldArms.length] : cyanArms[(waveCycle + 1) % cyanArms.length];

    const startArmOrder = [g1, c1, thirdArm];
    const coreLinks = TREE.adj.get(TREE.coreId) || [];

    startArmOrder.forEach((armIdx, idx) => {
      const targetStartId = TREE.startIds[armIdx];
      const link = coreLinks.find((l) => l.to === targetStartId);
      if (link) {
        const pal = TREE.nodes[targetStartId].palette;
        launchFrontierOnLink(TREE.coreId, link, pal, idx * 0.14, 1.0);
      }
    });
  }

  function handleNodeHit(frontier) {
    const edge = TREE.edges[frontier.edgeIdx];
    const dest = TREE.nodes[frontier.to];
    const hitPal = dest.palette === 'orchid' ? 'orchid' : frontier.palette;

    edge.alloc = 1.0;
    edge.hitFlash = 1.0;

    if (dest.alloc < 0.5) {
      allocatedNodeCount += 1;
    }
    dest.alloc = 1.0;
    dest.hitFlash = 1.0;

    // Crisp visual impact ring on node arrival
    spawnHitRing(dest, hitPal, 1.0);

    // If still below target fill ratio, step cleanly to the next connected unallocated node!
    const fillRatio = allocatedNodeCount / TREE.nodes.length;
    if (wavePhase !== 'expanding' || fillRatio >= TARGET_ALLOC_RATIO) {
      return;
    }

    // Tactile cadence micro-beat (brief beat on small nodes, dramatic lock-in beat on Notables/Keystones!)
    const hitBeat =
      dest.type === 'keystone'
        ? 0.30
        : dest.type === 'notable' || dest.type === 'socket'
          ? 0.20
          : dest.type === 'start' || dest.type === 'highway'
            ? 0.12
            : 0.06;

    const nextLink = pickNextEdgeFrom(dest.id, frontier.preferredPalette, frontier.from);
    if (nextLink) {
      launchFrontierOnLink(dest.id, nextLink, frontier.preferredPalette, hitBeat, 1.0);

      // Occasionally fork at a highway/start junction if we have room under the concurrency cap
      if (
        frontiers.length < MAX_CONCURRENT_FRONTIERS &&
        (dest.type === 'start' || dest.type === 'highway' || dest.wheelId >= 0) &&
        Math.random() < 0.35
      ) {
        const forkLink = pickNextEdgeFrom(dest.id, frontier.preferredPalette, frontier.from);
        if (forkLink && forkLink.edgeIdx !== nextLink.edgeIdx) {
          launchFrontierOnLink(dest.id, forkLink, frontier.preferredPalette, hitBeat + 0.12, 0.96);
        }
      }
    } else {
      // Frontier reached a keystone or finished a wheel — respawn from an allocated spine junction!
      spawnBranchFromAllocated(frontier.preferredPalette);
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
    if (isPaused) {
      renderFrame(0);
    }
  }

  // Completely steady camera — ZERO window.scrollY coupling!
  function configureCamera(viewH, centerOffsetY, yawOffset = 0) {
    const isMobile = width < 768;
    const isTablet = width >= 768 && width < 1120;

    if (isMobile) {
      cam.cx = width * 0.50;
      cam.cy = centerOffsetY + viewH * 0.36;
    } else if (isTablet) {
      cam.cx = width * 0.46;
      cam.cy = centerOffsetY + viewH * 0.40;
    } else {
      // Desktop 1440px: Central Origin sits cleanly unobstructed between Hero copy & Electron window!
      cam.cx = width * 0.425;
      cam.cy = centerOffsetY + viewH * 0.34;
    }

    const refSpan = isMobile ? Math.min(width, viewH) * 1.12 : Math.min(width * 0.90, viewH * 1.22);
    const baseZoom = Math.max(0.50, Math.min(0.95, refSpan / 1110));
    const breathScale = 1.0 + Math.sin(simTime * 0.28) * 0.012;

    cam.fov = 1080;
    cam.dist = 1140 / (baseZoom * breathScale);

    // Calm, steady ambient cosmic rotation + very subtle mouse parallax (zero scroll warping!)
    const yaw = -0.22 + simTime * 0.016 + yawOffset + smoothMouseX * 0.08;
    const pitch = (isMobile ? 0.38 : 0.47) + smoothMouseY * 0.07;
    const roll = -0.13 + Math.sin(simTime * 0.11) * 0.025 - smoothMouseX * 0.04;

    cam.cosY = Math.cos(yaw);
    cam.sinY = Math.sin(yaw);
    cam.cosP = Math.cos(pitch);
    cam.sinP = Math.sin(pitch);
    cam.cosR = Math.cos(roll);
    cam.sinR = Math.sin(roll);
  }

  function project3D(wx, wy, wz, out) {
    const x1 = wx * cam.cosY - wy * cam.sinY;
    const y1 = wx * cam.sinY + wy * cam.cosY;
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
     SIMULATION STEP (Center-Outward Node Hits, Cooling Cycle, Stars)
     ------------------------------------------------------------------------ */
  function stepSimulation(dt) {
    simTime += dt;
    phaseTimer += dt;

    smoothMouseX += (targetMouseX - smoothMouseX) * Math.min(1, dt * 4.5);
    smoothMouseY += (targetMouseY - smoothMouseY) * Math.min(1, dt * 4.5);

    // Gentle expanding cosmic ripple rings from the origin
    for (let i = 0; i < pulseRings.length; i++) {
      pulseRings[i] = (pulseRings[i] + dt * 0.052) % 1;
    }

    // Slow outward starfield & spiral dust drift
    for (let i = 0; i < stars.length; i++) {
      const s = stars[i];
      s.radius += s.speed * dt;
      s.angle += 0.008 * dt;
      if (s.radius > 1280) {
        s.radius = 45 + rng() * 140;
        s.angle = rng() * Math.PI * 2;
      }
    }

    for (let i = 0; i < spiralDust.length; i++) {
      const d = spiralDust[i];
      d.radius += d.speed * dt;
      if (d.radius > 760) {
        d.radius = 70 + rng() * 90;
      }
    }

    // Decay crisp hit flashes & pointer hover smoothly
    const flashDecay = Math.exp(-dt * 3.0);
    const hoverDecay = Math.exp(-dt * 4.2);
    for (let i = 0; i < TREE.nodes.length; i++) {
      const n = TREE.nodes[i];
      n.hitFlash *= flashDecay;
      n.hover *= hoverDecay;
    }
    for (let i = 0; i < TREE.edges.length; i++) {
      TREE.edges[i].hitFlash *= flashDecay;
    }

    // Advance active center-outward allocation frontiers
    for (let i = frontiers.length - 1; i >= 0; i--) {
      const f = frontiers[i];
      if (f.wait > 0) {
        f.wait -= dt;
        continue;
      }
      f.t += f.speed * dt;
      if (f.t >= 1) {
        frontiers.splice(i, 1);
        handleNodeHit(f);
      }
    }

    // Lifecycle state machine: expanding -> brief hold -> smooth fade/cool -> fresh center wave
    if (wavePhase === 'expanding') {
      const fillRatio = allocatedNodeCount / TREE.nodes.length;
      if (fillRatio >= TARGET_ALLOC_RATIO) {
        if (frontiers.length === 0) {
          wavePhase = 'holding';
          phaseTimer = 0;
        }
      } else if (frontiers.length < MAX_CONCURRENT_FRONTIERS) {
        // Keep 2-3 concurrent outward branches actively hitting nodes!
        const spawned = spawnBranchFromAllocated(
          frontiers.length % 2 === 0 ? 'gold' : 'cyan'
        );
        if (!spawned && frontiers.length === 0) {
          wavePhase = 'holding';
          phaseTimer = 0;
        }
      }
    } else if (wavePhase === 'holding') {
      if (phaseTimer >= 3.6) {
        wavePhase = 'cooling';
        phaseTimer = 0;
      }
    } else if (wavePhase === 'cooling') {
      // Smoothly cool older trails back toward crisp unallocated skeleton (outer edges fade first!)
      const coolRate = dt * 0.42;
      let anyWarm = false;
      for (let i = 0; i < TREE.nodes.length; i++) {
        if (i === TREE.coreId) continue;
        const n = TREE.nodes[i];
        if (n.alloc > 0) {
          n.alloc = Math.max(0, n.alloc - coolRate * (0.75 + n.rNorm * 0.65));
          if (n.alloc > 0.02) anyWarm = true;
        }
      }
      for (let i = 0; i < TREE.edges.length; i++) {
        const e = TREE.edges[i];
        if (e.alloc > 0) {
          const avgR = (TREE.nodes[e.a].rNorm + TREE.nodes[e.b].rNorm) * 0.5;
          e.alloc = Math.max(0, e.alloc - coolRate * (0.8 + avgR * 0.65));
          if (e.alloc > 0.02) anyWarm = true;
        }
      }
      if (!anyWarm || phaseTimer >= 3.4) {
        startFreshCenterWave();
      }
    }

    // Advance node hit impact rings
    for (let i = hitRings.length - 1; i >= 0; i--) {
      const hr = hitRings[i];
      hr.life += dt;
      const p = Math.min(1, hr.life / hr.maxLife);
      // Fast punchy ease-out expansion
      const eased = 1 - Math.pow(1 - p, 3);
      hr.radius = 4 + (hr.maxRadius - 4) * eased;
      if (hr.life >= hr.maxLife) {
        hitRings.splice(i, 1);
      }
    }

    // Advance click-on-void shockwaves
    for (let i = shockwaves.length - 1; i >= 0; i--) {
      const sw = shockwaves[i];
      sw.life += dt;
      sw.radius += dt * 340;
      if (sw.life >= sw.maxLife) {
        shockwaves.splice(i, 1);
      }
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

    project3D(0, 0, -24, tmpPt);
    const coreRad = 480 * tmpPt.persp;
    ctx.globalAlpha = 0.96;
    ctx.drawImage(SPRITES.nebulaGold, tmpPt.sx - coreRad, tmpPt.sy - coreRad, coreRad * 2, coreRad * 2);

    const lobes = [
      { r: 290, a: -0.45, z: -26, sprite: SPRITES.nebulaCyan, size: 380, alpha: 0.78 },
      { r: 350, a: 0.65, z: -32, sprite: SPRITES.nebulaCyan, size: 350, alpha: 0.68 },
      { r: 320, a: 2.35, z: -26, sprite: SPRITES.nebulaGold, size: 390, alpha: 0.80 },
      { r: 340, a: 3.45, z: -30, sprite: SPRITES.nebulaGold, size: 360, alpha: 0.72 },
      { r: 360, a: -1.15, z: -24, sprite: SPRITES.nebulaOrchid, size: 270, alpha: 0.56 },
      { r: 440, a: -0.22, z: -26, sprite: SPRITES.nebulaOrchid, size: 240, alpha: 0.50 }
    ];

    for (let i = 0; i < lobes.length; i++) {
      const lb = lobes[i];
      const p = spiralCoord(lb.r, lb.a, 0, lb.z);
      project3D(p.x, p.y, p.z, tmpPt);
      const rad = lb.size * tmpPt.persp;
      ctx.globalAlpha = lb.alpha * (0.9 + 0.1 * Math.sin(simTime * 0.45 + i));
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
      if (tmpPt.sx < -20 || tmpPt.sx > width + 20 || tmpPt.sy < -20 || tmpPt.sy > height + 20) {
        continue;
      }
      const radialFade =
        Math.min(1, (s.radius - 45) / 140) * Math.min(1, (1280 - s.radius) / 220);
      const twinkle = 0.68 + 0.32 * Math.sin(simTime * s.twinkleSpeed + s.phase);
      const alpha = Math.max(0, s.alpha * radialFade * twinkle * Math.min(1.15, tmpPt.persp));
      if (alpha < 0.03) continue;

      const rad = Math.max(0.55, s.size * tmpPt.persp);
      ctx.fillStyle = `rgba(${s.color}, ${alpha.toFixed(3)})`;
      ctx.beginPath();
      ctx.arc(tmpPt.sx, tmpPt.sy, rad, 0, Math.PI * 2);
      ctx.fill();

      if (s.heroGlint && rad > 1.05) {
        const armLen = rad * 4.2;
        ctx.strokeStyle = `rgba(${s.color}, ${(alpha * 0.45).toFixed(3)})`;
        ctx.lineWidth = 0.75;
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
      if (tmpPt.sx < -12 || tmpPt.sx > width + 12 || tmpPt.sy < -12 || tmpPt.sy > height + 12) {
        continue;
      }
      const fade =
        Math.min(1, (d.radius - 70) / 110) * Math.min(1, (760 - d.radius) / 150);
      const shimmer = 0.72 + 0.28 * Math.sin(simTime * 1.4 + d.phase);
      const alpha = d.alpha * fade * shimmer * Math.min(1.1, tmpPt.persp);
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
      { r: 92, alpha: 0.24, width: 1.0, ticks: 24, tickLen: 6 },
      { r: 214, alpha: 0.20, width: 1.0, ticks: 60, tickLen: 7 },
      { r: 412, alpha: 0.19, width: 1.05, ticks: 96, tickLen: 9 },
      { r: 586, alpha: 0.22, width: 1.15, ticks: 120, tickLen: 12 }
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

    ctx.strokeStyle = 'rgba(200, 168, 107, 0.10)';
    ctx.lineWidth = 0.85;
    ctx.beginPath();
    for (let k = 0; k < 6; k++) {
      const a = k * (Math.PI / 3) - Math.PI / 6;
      project3D(Math.cos(a) * 92, Math.sin(a) * 92, 0, tmpPt);
      project3D(Math.cos(a) * 760, Math.sin(a) * 760, -72, tmpPt2);
      ctx.moveTo(tmpPt.sx, tmpPt.sy);
      ctx.lineTo(tmpPt2.sx, tmpPt2.sy);
    }
    ctx.stroke();

    // Soft outward expanding cosmic waves from the origin
    ctx.globalCompositeOperation = 'lighter';
    for (let p = 0; p < pulseRings.length; p++) {
      const prog = pulseRings[p];
      const r = 70 + prog * 680;
      const fade = Math.sin(prog * Math.PI) * 0.16;
      if (fade < 0.01) continue;
      const dish = -Math.pow(Math.min(1.15, r / MAX_TREE_R), 1.85) * 56;

      ctx.strokeStyle =
        p === 0
          ? `rgba(229, 198, 135, ${fade.toFixed(3)})`
          : `rgba(122, 206, 236, ${(fade * 0.82).toFixed(3)})`;
      ctx.lineWidth = 1.4;
      ctx.beginPath();
      for (let s = 0; s <= 72; s++) {
        const a = (s / 72) * Math.PI * 2;
        project3D(Math.cos(a) * r, Math.sin(a) * r, dish, tmpPt);
        if (s === 0) ctx.moveTo(tmpPt.sx, tmpPt.sy);
        else ctx.lineTo(tmpPt.sx, tmpPt.sy);
      }
      ctx.stroke();
    }

    ctx.restore();
  }

  function drawMasteryWheelRings() {
    ctx.save();
    for (let i = 0; i < TREE.wheels.length; i++) {
      const w = TREE.wheels[i];
      const notable = TREE.nodes[w.notableId];
      const energy = Math.min(1, notable ? notable.alloc + notable.hitFlash + notable.hover : 0);
      const pal = PALETTES[w.palette] || PALETTES.gold;

      ctx.beginPath();
      for (let s = 0; s <= 24; s++) {
        const a = (s / 24) * Math.PI * 2;
        project3D(w.x + Math.cos(a) * w.radius, w.y + Math.sin(a) * w.radius, w.z, tmpPt);
        if (s === 0) ctx.moveTo(tmpPt.sx, tmpPt.sy);
        else ctx.lineTo(tmpPt.sx, tmpPt.sy);
      }
      ctx.strokeStyle =
        energy > 0.25
          ? `rgba(${pal.rgb}, ${(0.18 + energy * 0.22).toFixed(3)})`
          : 'rgba(200, 168, 107, 0.16)';
      ctx.lineWidth = 0.9;
      ctx.stroke();

      project3D(w.x, w.y, w.z, tmpPt);
      const rCross = Math.max(2.5, w.radius * 0.24 * tmpPt.persp);
      ctx.strokeStyle =
        energy > 0.25
          ? `rgba(${pal.rgb}, ${(0.22 + energy * 0.26).toFixed(3)})`
          : 'rgba(200, 168, 107, 0.16)';
      ctx.beginPath();
      ctx.moveTo(tmpPt.sx - rCross, tmpPt.sy);
      ctx.lineTo(tmpPt.sx + rCross, tmpPt.sy);
      ctx.moveTo(tmpPt.sx, tmpPt.sy - rCross);
      ctx.lineTo(tmpPt.sx, tmpPt.sy + rCross);
      ctx.stroke();
    }
    ctx.restore();
  }

  function drawEdges() {
    // Pass 1: Crisp visible unallocated PoE 2 brass skeleton
    ctx.save();
    ctx.lineCap = 'round';
    for (let i = 0; i < TREE.edges.length; i++) {
      const e = TREE.edges[i];
      const na = TREE.nodes[e.a];
      const nb = TREE.nodes[e.b];
      const avgPersp = (na.persp + nb.persp) * 0.5;
      const depthAlpha = Math.max(0.55, Math.min(1.15, avgPersp));

      const isHighway = e.kind === 'highway' || e.kind === 'core' || e.kind === 'keystone';
      const isFrontier = e.kind === 'frontier';
      const baseAlpha = isFrontier ? 0.16 : isHighway ? 0.32 : 0.25;
      const widthScale = isHighway ? 1.55 : isFrontier ? 0.95 : 1.15;

      ctx.strokeStyle = `rgba(206, 174, 114, ${(baseAlpha * depthAlpha).toFixed(3)})`;
      ctx.lineWidth = Math.max(0.75, widthScale * avgPersp);
      ctx.beginPath();
      ctx.moveTo(na.sx, na.sy);
      ctx.lineTo(nb.sx, nb.sy);
      ctx.stroke();
    }
    ctx.restore();

    // Pass 2: Locked allocated pathways (warm gold / glacial cyan / orchid keystone tips)
    ctx.save();
    ctx.globalCompositeOperation = 'lighter';
    ctx.lineCap = 'round';

    for (let i = 0; i < TREE.edges.length; i++) {
      const e = TREE.edges[i];
      const na = TREE.nodes[e.a];
      const nb = TREE.nodes[e.b];
      const hoverBoost = Math.max(na.hover, nb.hover);
      const shimmer =
        e.alloc > 0 ? 0.92 + 0.08 * Math.sin(simTime * 1.4 - (na.rNorm + nb.rNorm) * 2.2) : 0;
      const energy = Math.min(1.45, e.alloc * shimmer + e.hitFlash * 0.85 + hoverBoost * 0.85);
      if (energy < 0.06) continue;

      const avgPersp = (na.persp + nb.persp) * 0.5;
      const pal = PALETTES[e.palette] || PALETTES.gold;
      const isMajor = e.kind === 'highway' || e.kind === 'core' || e.kind === 'keystone';

      // Soft outer bloom stroke
      ctx.strokeStyle = `rgba(${pal.rgb}, ${(Math.min(0.36, energy * 0.22)).toFixed(3)})`;
      ctx.lineWidth = Math.max(2.6, (isMajor ? 6.8 : 5.0) * avgPersp);
      ctx.beginPath();
      ctx.moveTo(na.sx, na.sy);
      ctx.lineTo(nb.sx, nb.sy);
      ctx.stroke();

      // Razor-crisp luminous inner filament
      ctx.strokeStyle = `rgba(${pal.rgb}, ${(Math.min(0.98, 0.36 + energy * 0.58)).toFixed(3)})`;
      ctx.lineWidth = Math.max(1.1, (isMajor ? 2.15 : 1.55) * avgPersp);
      ctx.beginPath();
      ctx.moveTo(na.sx, na.sy);
      ctx.lineTo(nb.sx, nb.sy);
      ctx.stroke();
    }
    ctx.restore();
  }

  function drawActiveFrontiersAndImpacts() {
    ctx.save();
    ctx.globalCompositeOperation = 'lighter';
    ctx.lineCap = 'round';

    // 1. Live growing edge-to-edge traveling filaments visibly tracing from node -> next node!
    for (let i = 0; i < frontiers.length; i++) {
      const f = frontiers[i];
      if (f.wait > 0) continue;

      const na = TREE.nodes[f.from];
      const nb = TREE.nodes[f.to];
      const pal = PALETTES[f.palette] || PALETTES.gold;

      const prog = Math.min(1, Math.max(0, f.t));
      // Smooth ease-in-out glide along the connected edge
      const eased = prog < 0.5 ? 2 * prog * prog : 1 - Math.pow(-2 * prog + 2, 2) / 2;
      const hx = na.sx + (nb.sx - na.sx) * eased;
      const hy = na.sy + (nb.sy - na.sy) * eased;
      const pScale = na.persp + (nb.persp - na.persp) * eased;

      // Full growing filament bloom from origin node to leading plasma head
      ctx.strokeStyle = `rgba(${pal.rgb}, 0.36)`;
      ctx.lineWidth = Math.max(4.0, 8.2 * pScale);
      ctx.beginPath();
      ctx.moveTo(na.sx, na.sy);
      ctx.lineTo(hx, hy);
      ctx.stroke();

      // Hot core tracing beam
      ctx.strokeStyle = pal.core;
      ctx.lineWidth = Math.max(1.8, 2.8 * pScale);
      ctx.beginPath();
      ctx.moveTo(na.sx, na.sy);
      ctx.lineTo(hx, hy);
      ctx.stroke();

      // Leading bright plasma head
      const glowR = 20 * pScale;
      ctx.drawImage(SPRITES[pal.glowKey], hx - glowR, hy - glowR, glowR * 2, glowR * 2);

      ctx.fillStyle = '#FFFFFF';
      ctx.beginPath();
      ctx.arc(hx, hy, Math.max(2.0, 3.0 * pScale), 0, Math.PI * 2);
      ctx.fill();
    }

    // 2. Crisp expanding impact rings on each node hit!
    for (let i = 0; i < hitRings.length; i++) {
      const hr = hitRings[i];
      const prog = hr.life / hr.maxLife;
      const alpha = (1 - prog) * (1 - prog) * 0.92;
      const pal = PALETTES[hr.palette] || PALETTES.gold;

      ctx.strokeStyle = `rgba(${pal.rgb}, ${alpha.toFixed(3)})`;
      ctx.lineWidth = Math.max(1.0, (hr.doubleRing ? 2.4 : 1.8) * (1 - prog * 0.45));
      ctx.beginPath();
      for (let s = 0; s <= 32; s++) {
        const a = (s / 32) * Math.PI * 2;
        project3D(hr.wx + Math.cos(a) * hr.radius, hr.wy + Math.sin(a) * hr.radius, hr.wz, tmpPt);
        if (s === 0) ctx.moveTo(tmpPt.sx, tmpPt.sy);
        else ctx.lineTo(tmpPt.sx, tmpPt.sy);
      }
      ctx.stroke();

      // Secondary inner echo ring for Notable / Socket / Keystone hits!
      if (hr.doubleRing && prog < 0.85) {
        const innerR = hr.radius * 0.62;
        ctx.strokeStyle = `rgba(255, 250, 238, ${(alpha * 0.72).toFixed(3)})`;
        ctx.lineWidth = 1.25;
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

    // 3. Click-on-void radial shockwaves
    for (let i = 0; i < shockwaves.length; i++) {
      const sw = shockwaves[i];
      const prog = sw.life / sw.maxLife;
      const alpha = (1 - prog) * (1 - prog) * 0.78;
      const pal = PALETTES[sw.palette] || PALETTES.gold;

      ctx.strokeStyle = `rgba(${pal.rgb}, ${alpha.toFixed(3)})`;
      ctx.lineWidth = 2.2 * (1 - prog * 0.5);
      ctx.beginPath();
      for (let s = 0; s <= 48; s++) {
        const a = (s / 48) * Math.PI * 2;
        project3D(sw.wx + Math.cos(a) * sw.radius, sw.wy + Math.sin(a) * sw.radius, sw.wz, tmpPt);
        if (s === 0) ctx.moveTo(tmpPt.sx, tmpPt.sy);
        else ctx.lineTo(tmpPt.sx, tmpPt.sy);
      }
      ctx.stroke();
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

  function drawNodes() {
    const ordered = TREE.nodes.slice().sort((a, b) => b.sz - a.sz);

    // Pre-pass: additive starlight glow halos + bright impact flashes
    ctx.save();
    ctx.globalCompositeOperation = 'lighter';
    for (let i = 0; i < ordered.length; i++) {
      const n = ordered[i];
      const breathe = 0.90 + 0.10 * Math.sin(simTime * 1.8 + n.phase);
      const energy = Math.min(1.8, n.alloc * breathe + n.hitFlash * 1.25 + n.hover * 0.95);
      if (energy < 0.12) continue;

      const pal = PALETTES[n.palette] || PALETTES.gold;
      const baseHalo =
        n.type === 'core'
          ? 68
          : n.type === 'keystone'
            ? 48
            : n.type === 'notable' || n.type === 'start'
              ? 34
              : n.type === 'socket'
                ? 28
                : 17;
      const haloR = baseHalo * n.persp * (0.85 + energy * 0.34);
      ctx.globalAlpha = Math.min(0.95, energy * (n.type === 'small' ? 0.38 : 0.66));
      ctx.drawImage(SPRITES[pal.glowKey], n.sx - haloR, n.sy - haloR, haloR * 2, haloR * 2);
    }
    ctx.restore();

    // Main pass: ultra-crisp PoE 2 architectural sockets, notables, jewels & keystones
    ctx.save();
    for (let i = 0; i < ordered.length; i++) {
      const n = ordered[i];
      if (n.sx < -40 || n.sx > width + 40 || n.sy < -40 || n.sy > height + 40) continue;

      const energy = Math.min(1.6, n.alloc + n.hitFlash * 1.1 + n.hover);
      const isLit = energy > 0.22;
      const pal = PALETTES[n.palette] || PALETTES.gold;
      const p = n.persp;
      const hitPop = 1 + n.hitFlash * 0.22; // crisp tactile scale pop on impact!

      if (n.type === 'core') {
        const r = Math.max(9.5, 15 * p * hitPop);
        ctx.fillStyle = '#0A0C12';
        ctx.beginPath();
        ctx.arc(n.sx, n.sy, r, 0, Math.PI * 2);
        ctx.fill();

        ctx.strokeStyle = '#F3D28B';
        ctx.lineWidth = Math.max(1.5, 2.2 * p);
        ctx.stroke();

        ctx.strokeStyle = 'rgba(229, 198, 135, 0.62)';
        ctx.lineWidth = Math.max(0.85, 1.1 * p);
        ctx.beginPath();
        ctx.arc(n.sx, n.sy, r * 1.52, 0, Math.PI * 2);
        ctx.stroke();

        ctx.fillStyle = '#FFF7DE';
        ctx.beginPath();
        ctx.arc(n.sx, n.sy, r * 0.48, 0, Math.PI * 2);
        ctx.fill();

        ctx.strokeStyle = 'rgba(255, 245, 216, 0.82)';
        ctx.lineWidth = 1.05;
        const cl = r * 2.0;
        ctx.beginPath();
        ctx.moveTo(n.sx - cl, n.sy);
        ctx.lineTo(n.sx + cl, n.sy);
        ctx.moveTo(n.sx, n.sy - cl);
        ctx.lineTo(n.sx, n.sy + cl);
        ctx.stroke();
      } else if (n.type === 'keystone') {
        const r = Math.max(7.5, 11.8 * p * hitPop);
        const rot = Math.PI / 8 + simTime * 0.06;

        drawOctagonPath(n.sx, n.sy, r * 1.38, rot);
        ctx.strokeStyle = isLit
          ? `rgba(${pal.rgb}, ${(0.48 + Math.min(0.45, energy * 0.35)).toFixed(3)})`
          : 'rgba(206, 174, 114, 0.34)';
        ctx.lineWidth = Math.max(0.85, 1.15 * p);
        ctx.stroke();

        drawOctagonPath(n.sx, n.sy, r, rot);
        ctx.fillStyle = '#0B0D14';
        ctx.fill();
        ctx.strokeStyle = isLit ? (n.hitFlash > 0.35 ? '#FFFFFF' : pal.bright) : 'rgba(214, 184, 126, 0.56)';
        ctx.lineWidth = Math.max(1.3, 1.85 * p);
        ctx.stroke();

        drawDiamondPath(n.sx, n.sy, r * 0.56);
        ctx.fillStyle = isLit ? (n.hitFlash > 0.35 ? '#FFFFFF' : pal.core) : 'rgba(200, 168, 107, 0.26)';
        ctx.fill();
      } else if (n.type === 'socket') {
        const r = Math.max(5.5, 8.8 * p * hitPop);
        drawDiamondPath(n.sx, n.sy, r);
        ctx.fillStyle = '#0B0E16';
        ctx.fill();
        ctx.strokeStyle = isLit ? (n.hitFlash > 0.35 ? '#FFFFFF' : pal.bright) : 'rgba(210, 178, 118, 0.55)';
        ctx.lineWidth = Math.max(1.2, 1.7 * p);
        ctx.stroke();

        drawDiamondPath(n.sx, n.sy, r * 0.52);
        if (isLit) {
          ctx.fillStyle = n.hitFlash > 0.35 ? '#FFFFFF' : pal.core;
          ctx.fill();
        } else {
          ctx.strokeStyle = 'rgba(200, 168, 107, 0.36)';
          ctx.lineWidth = 0.8;
          ctx.stroke();
        }
      } else if (n.type === 'notable' || n.type === 'start') {
        const r = Math.max(5.0, (n.type === 'start' ? 8.4 : 7.8) * p * hitPop);

        ctx.beginPath();
        ctx.arc(n.sx, n.sy, r * 1.34, 0, Math.PI * 2);
        ctx.strokeStyle = isLit
          ? `rgba(${pal.rgb}, ${(0.38 + Math.min(0.45, energy * 0.36)).toFixed(3)})`
          : 'rgba(206, 174, 114, 0.28)';
        ctx.lineWidth = Math.max(0.75, 1.0 * p);
        ctx.stroke();

        ctx.beginPath();
        ctx.arc(n.sx, n.sy, r, 0, Math.PI * 2);
        ctx.fillStyle = '#0B0D14';
        ctx.fill();
        ctx.strokeStyle = isLit ? (n.hitFlash > 0.35 ? '#FFFFFF' : pal.bright) : 'rgba(212, 182, 124, 0.55)';
        ctx.lineWidth = Math.max(1.15, 1.6 * p);
        ctx.stroke();

        ctx.beginPath();
        ctx.arc(n.sx, n.sy, r * (isLit ? 0.52 : 0.28), 0, Math.PI * 2);
        ctx.fillStyle = isLit ? (n.hitFlash > 0.35 ? '#FFFFFF' : pal.core) : 'rgba(200, 168, 107, 0.30)';
        ctx.fill();
      } else {
        const isJunction = n.type === 'highway';
        const r = Math.max(2.2, (isJunction ? 4.5 : 3.2) * p * hitPop);

        ctx.beginPath();
        ctx.arc(n.sx, n.sy, r, 0, Math.PI * 2);
        ctx.fillStyle = '#0B0D14';
        ctx.fill();
        ctx.strokeStyle = isLit
          ? n.hitFlash > 0.4
            ? '#FFFFFF'
            : `rgba(${pal.rgb}, ${(0.72 + Math.min(0.28, energy * 0.25)).toFixed(3)})`
          : 'rgba(208, 178, 122, 0.46)';
        ctx.lineWidth = Math.max(0.85, (isJunction ? 1.4 : 1.05) * p);
        ctx.stroke();

        if (isLit) {
          ctx.beginPath();
          ctx.arc(n.sx, n.sy, r * 0.56, 0, Math.PI * 2);
          ctx.fillStyle = n.hitFlash > 0.4 ? '#FFFFFF' : pal.core;
          ctx.fill();
        }
      }
    }
    ctx.restore();
  }

  function renderProjectedScene(dt) {
    for (let i = 0; i < TREE.nodes.length; i++) {
      const n = TREE.nodes[i];
      const waveExpand = 1 + Math.sin(simTime * 0.48 - n.rNorm * 2.8) * 0.008;
      project3D(n.x * waveExpand, n.y * waveExpand, n.z, n);
    }

    // Subtle mouse hover glow on nearest node & adjacent connections
    if (pointerActive && dt > 0) {
      let bestDistSq = 116 * 116;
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
        nearest.hover = Math.min(1.1, nearest.hover + dt * 5.0);
        const links = TREE.adj.get(nearest.id) || [];
        for (let i = 0; i < links.length; i++) {
          TREE.nodes[links[i].to].hover = Math.min(0.75, TREE.nodes[links[i].to].hover + dt * 2.8);
        }
      }
    }

    drawNebulaBackdrop();
    drawStarfield();
    drawAstrolabeRings();
    drawMasteryWheelRings();
    drawEdges();
    drawActiveFrontiersAndImpacts();
    drawNodes();
  }

  function renderFrame(dt) {
    if (dt > 0) {
      stepSimulation(dt);
    }

    ctx.save();
    ctx.scale(dpr, dpr);
    ctx.clearRect(0, 0, width, height);

    // Ultra-tall full-page capture support (steady vertical cosmic cadence, zero scroll warping)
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
     ANIMATION LOOP & INTERACTIVE SHOCKWAVE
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

    if (nearest.alloc < 0.5) allocatedNodeCount += 1;
    nearest.alloc = 1.0;
    nearest.hitFlash = 1.0;
    spawnHitRing(nearest, nearest.palette, 1.35);

    shockwaves.push({
      wx: nearest.x,
      wy: nearest.y,
      wz: nearest.z,
      radius: 10,
      life: 0,
      maxLife: 0.95,
      palette: nearest.palette
    });

    // Launch live allocation walkers stepping directly out from the clicked node!
    const links = TREE.adj.get(nearest.id) || [];
    let launched = 0;
    for (let i = 0; i < links.length && launched < 2; i++) {
      const lk = links[i];
      if (TREE.edges[lk.edgeIdx].alloc < 0.5) {
        launchFrontierOnLink(nearest.id, lk, nearest.palette, 0, 1.25);
        launched += 1;
      }
    }

    if (isPaused) {
      renderFrame(0);
    }
  }

  /* ------------------------------------------------------------------------
     EVENT BINDINGS (Zero scroll listeners! Passive pointer + click shockwave)
     ------------------------------------------------------------------------ */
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

  // Expose clean controller & diagnostic handle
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
    restartWave() {
      startFreshCenterWave();
      if (isPaused) renderFrame(0);
    },
    getState() {
      return {
        phase: wavePhase,
        allocatedNodeCount,
        activeFrontiers: frontiers.length,
        activeHitRings: hitRings.length,
        cameraCenter: [cam.cx, cam.cy],
        cameraDist: cam.dist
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
  startFreshCenterWave();

  // If reduced-motion (static frame), advance ~12s logically so a vivid allocated tree is shown
  if (prefersReducedMotion || params.get('static_bg') === '1') {
    for (let s = 0; s < 240; s++) {
      stepSimulation(0.05);
    }
    renderFrame(0);
  } else {
    renderFrame(0.016);
    startLoop();
  }
})();
