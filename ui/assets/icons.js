/* ==========================================================================
   Omen v7.0 — Path of Exile 2 Wraeclast Obsidian & Burnished Gold Icon Library
   Zero emojis, zero external CDNs — authentic dark-fantasy ARPG vector craft
   Backward-compatible exports: window.ARC_ICONS, window.ICONS, window.OMEN_ICONS
   ========================================================================== */
(() => {
  let _uid = 0;
  const nextId = (prefix) => `${prefix}_${++_uid}`;

  const escAttr = (val) =>
    String(val == null ? "" : val)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;");

  const svg = (d, cls = "ico", vb = "0 0 24 24") =>
    `<svg class="${cls}" viewBox="${vb}" fill="none" stroke="currentColor" stroke-width="1.65" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${d}</svg>`;

  // Official Omen Brand Mark (matches GitHub / taskbar / tray logo — burnished brass slit ring + rose-pink keystone meridian)
  function brandCrest() {
    const gBrass = nextId("omenBrassMark");
    const gPink = nextId("omenPinkMeridian");
    const mSlit = nextId("omenSlitMark");
    return `<svg class="brand-crest" viewBox="0 0 64 64" fill="none" aria-hidden="true">
      <defs>
        <linearGradient id="${gBrass}" x1="10" y1="10" x2="54" y2="54" gradientUnits="userSpaceOnUse">
          <stop offset="0%" stop-color="#DEC28B"/>
          <stop offset="52%" stop-color="#C8A86B"/>
          <stop offset="100%" stop-color="#A68851"/>
        </linearGradient>
        <linearGradient id="${gPink}" x1="-30" y1="0" x2="30" y2="0" gradientUnits="userSpaceOnUse">
          <stop offset="0%" stop-color="#C8A86B"/>
          <stop offset="28%" stop-color="#F462BC"/>
          <stop offset="50%" stop-color="#FFA6E4"/>
          <stop offset="72%" stop-color="#F462BC"/>
          <stop offset="100%" stop-color="#C8A86B"/>
        </linearGradient>
        <mask id="${mSlit}">
          <rect width="64" height="64" fill="#FFFFFF"/>
          <g transform="translate(32 32) rotate(-45)">
            <rect x="-36" y="-2.75" width="72" height="5.5" fill="#000000"/>
          </g>
        </mask>
      </defs>
      <circle cx="32" cy="32" r="20.5" stroke="url(#${gBrass})" stroke-width="7.2" mask="url(#${mSlit})"/>
      <g transform="translate(32 32) rotate(-45)" stroke-linecap="square">
        <line x1="-30" y1="0" x2="30" y2="0" stroke="url(#${gPink})" stroke-width="1.6"/>
        <g stroke="#C8A86B" stroke-width="0.95" opacity="0.92">
          <line x1="-22" y1="0.8" x2="-22" y2="4.6"/>
          <line x1="-17.5" y1="0.8" x2="-17.5" y2="2.9"/>
          <line x1="-13" y1="0.8" x2="-13" y2="2.9"/>
          <line x1="-8.5" y1="0.8" x2="-8.5" y2="4.6"/>
          <line x1="8.5" y1="0.8" x2="8.5" y2="4.6"/>
          <line x1="13" y1="0.8" x2="13" y2="2.9"/>
          <line x1="17.5" y1="0.8" x2="17.5" y2="2.9"/>
          <line x1="22" y1="0.8" x2="22" y2="4.6"/>
        </g>
      </g>
      <polygon points="32,27.5 36.5,32 32,36.5 27.5,32" fill="#EC4899" stroke="#FFA6E4" stroke-width="0.8"/>
      <polygon points="32,29.8 34.2,32 32,34.2 29.8,32" fill="#FFEBF7"/>
    </svg>`;
  }

  // Lightweight Engraved Wraeclast Obsidian-Brass-Rose Astrolabe Backdrop SVG (6 primitives, 60fps GPU rotation)
  function astrolabeBackdrop() {
    const gBrass = nextId("omenAstBrass");
    const gMeridian = nextId("omenAstRose");
    return `<svg class="omen-astrolabe-svg" viewBox="0 0 1200 1200" fill="none" aria-hidden="true">
      <defs>
        <linearGradient id="${gBrass}" x1="120" y1="120" x2="1080" y2="1080" gradientUnits="userSpaceOnUse">
          <stop offset="0%" stop-color="#dec28b" stop-opacity="0.46"/>
          <stop offset="52%" stop-color="#c8a86b" stop-opacity="0.28"/>
          <stop offset="100%" stop-color="#8c703d" stop-opacity="0.22"/>
        </linearGradient>
        <linearGradient id="${gMeridian}" x1="160" y1="1040" x2="1040" y2="160" gradientUnits="userSpaceOnUse">
          <stop offset="0%" stop-color="#c8a86b" stop-opacity="0"/>
          <stop offset="28%" stop-color="#c8a86b" stop-opacity="0.26"/>
          <stop offset="50%" stop-color="#d46a9c" stop-opacity="0.42"/>
          <stop offset="72%" stop-color="#c8a86b" stop-opacity="0.26"/>
          <stop offset="100%" stop-color="#c8a86b" stop-opacity="0"/>
        </linearGradient>
      </defs>
      <!-- Outer Engraved Burnished Brass Ring + Micro-Ticks (2 primitives) -->
      <g class="omen-astrolabe-wheel">
        <circle cx="600" cy="600" r="548" stroke="url(#${gBrass})" stroke-width="0.95"/>
        <circle cx="600" cy="600" r="538" stroke="#c8a86b" stroke-opacity="0.30" stroke-width="2.5" stroke-dasharray="1 18"/>
      </g>
      <!-- Inner Counter-Rotating Engraved Brass Ring + Micro-Ticks (2 primitives) -->
      <g class="omen-astrolabe-wheel-inner">
        <circle cx="600" cy="600" r="344" stroke="url(#${gBrass})" stroke-width="0.75"/>
        <circle cx="600" cy="600" r="335" stroke="#c8a86b" stroke-opacity="0.22" stroke-width="2.2" stroke-dasharray="1 24"/>
      </g>
      <!-- Signature -45deg Omen Diagonal Meridian Hairline & Faint Rose Center Diamond (2 primitives) -->
      <line x1="160" y1="1040" x2="1040" y2="160" stroke="url(#${gMeridian})" stroke-width="0.85"/>
      <polygon points="600,584 616,600 600,616 584,600" fill="#d46a9c" fill-opacity="0.24" stroke="#d46a9c" stroke-opacity="0.34" stroke-width="0.75"/>
    </svg>`;
  }

  // Authentic PoE 2 Distilled Emotion Tier Palette
  // Greed=Gold, Guilt=Copper, Ire=Crimson, Paranoia=Emerald, Envy=Viridian,
  // Disgust=Olive, Despair=Sapphire, Fear=Steel-Blue, Suffering=Amethyst, Isolation=Silver-Gold
  function resolveEmotionPalette(name) {
    const k = String(name || "greed").toLowerCase().trim();
    if (k.includes("ire") || k === "crimson" || k === "red") {
      return { main: "#c94a4a", hi: "#e87a7a", deep: "#681f1f", facet: "#f7baba" };
    }
    if (k.includes("guilt") || k === "copper" || k === "unique") {
      return { main: "#c96e35", hi: "#e59660", deep: "#693312", facet: "#f5c6a3" };
    }
    if (k.includes("paranoia") || k === "emerald" || k === "green") {
      return { main: "#48a870", hi: "#72cf98", deep: "#1d5434", facet: "#b4ebd0" };
    }
    if (k.includes("envy") || k === "viridian" || k === "teal") {
      return { main: "#37967f", hi: "#67c4ad", deep: "#174b3e", facet: "#a8e6d7" };
    }
    if (k.includes("disgust") || k === "olive") {
      return { main: "#8b9b44", hi: "#b5c56b", deep: "#454e1d", facet: "#dae4a4" };
    }
    if (k.includes("despair") || k === "sapphire" || k === "blue" || k === "cyan") {
      return { main: "#5b9ee6", hi: "#84bafa", deep: "#244b78", facet: "#c2defc" };
    }
    if (k.includes("fear") || k === "steel" || k === "steel-blue") {
      return { main: "#6a88b0", hi: "#97b2d6", deep: "#2d3f57", facet: "#c6d7ee" };
    }
    if (k.includes("suffering") || k === "amethyst" || k === "violet" || k === "purple") {
      return { main: "#9d7ce0", hi: "#b89ae8", deep: "#4a337a", facet: "#ded1f7" };
    }
    if (k.includes("isolation") || k === "silver" || k === "silver-gold") {
      return { main: "#cfc3a6", hi: "#ece3cc", deep: "#6b624f", facet: "#faf6eb" };
    }
    if (k.includes("melancholy")) {
      return { main: "#5c6ea8", hi: "#879ad4", deep: "#273154", facet: "#c5d1f5" };
    }
    if (k.includes("ferocity")) {
      return { main: "#b83232", hi: "#e06060", deep: "#5c1414", facet: "#f7b5b5" };
    }
    if (k.includes("contempt")) {
      return { main: "#9e7438", hi: "#cfa261", deep: "#4d3515", facet: "#f0d4a8" };
    }
    // Default: Greed (Burnished Wraeclast Gold)
    return { main: "#c89e4f", hi: "#e8c57b", deep: "#6d5120", facet: "#f7e3b7" };
  }

  // Crisp Dark-Fantasy 13x13px PoE 2 Distilled Emotion Faceted Crystal Diamond SVG
  function emotionCrystal(name = "Greed") {
    const p = resolveEmotionPalette(name);
    const gBody = nextId("omenEmoBody");
    const gTop = nextId("omenEmoTop");
    return `<svg class="omen-emotion-crystal-svg" viewBox="0 0 14 14" width="13" height="13" fill="none" aria-hidden="true">
      <defs>
        <linearGradient id="${gBody}" x1="2" y1="1.5" x2="12" y2="12.5" gradientUnits="userSpaceOnUse">
          <stop offset="0%" stop-color="${p.hi}"/>
          <stop offset="48%" stop-color="${p.main}"/>
          <stop offset="100%" stop-color="${p.deep}"/>
        </linearGradient>
        <linearGradient id="${gTop}" x1="4" y1="1.5" x2="9" y2="7" gradientUnits="userSpaceOnUse">
          <stop offset="0%" stop-color="${p.facet}" stop-opacity="0.88"/>
          <stop offset="100%" stop-color="${p.hi}" stop-opacity="0.16"/>
        </linearGradient>
      </defs>
      <path d="M7 1L12.5 7L7 13L1.5 7L7 1Z" fill="url(#${gBody})" stroke="${p.hi}" stroke-opacity="0.82" stroke-width="0.9" stroke-linejoin="round"/>
      <path d="M7 1L9.6 7L7 13L4.4 7L7 1Z" fill="url(#${gTop})"/>
      <path d="M7 1L4.4 7H1.5L7 1Z" fill="${p.facet}" fill-opacity="0.28"/>
      <path d="M7 13L9.6 7H12.5L7 13Z" fill="#06080c" fill-opacity="0.34"/>
      <path d="M1.5 7H12.5M7 1L4.4 7L7 13M7 1L9.6 7L7 13" stroke="${p.facet}" stroke-opacity="0.36" stroke-width="0.55" stroke-linejoin="round"/>
      <circle cx="7" cy="6.6" r="0.9" fill="${p.facet}" fill-opacity="0.92"/>
    </svg>`;
  }

  // Backward-compatible thin alias for oilVial callers (zero regressions)
  function oilVial(variant = "Greed") {
    return emotionCrystal(variant);
  }

  // Authentic PoE 2 28x28 Dark-Fantasy Skill Emblem SVGs (Zero Emojis, Zero Neon!)
  // Supports exact role keys (rapid, galvanic, shockburst, voltaic, herald, wind,
  // efficiency, clarity, default) AND live PoE 2 skill / support / notable names.
  function skillEmblem(nameOrRole = "default") {
    const k = String(nameOrRole || "default").toLowerCase().trim();
    const gBg = nextId("omenSkBg");
    const gMain = nextId("omenSkMain");
    const gGlow = nextId("omenSkGlow");

    // 1. Shockburst / Grenades / Explosives — Forged Copper-Amber Radial Burst
    if (k.includes("shockburst") || k.includes("grenade") || k.includes("explos") || k.includes("ember") || k.includes("plasma") || k.includes("burst")) {
      return `<svg class="omen-skill-emblem is-amber" viewBox="0 0 28 28" width="28" height="28" fill="none" aria-hidden="true">
        <defs>
          <radialGradient id="${gBg}" cx="50%" cy="50%" r="50%">
            <stop offset="0%" stop-color="#d99b42" stop-opacity="0.40"/>
            <stop offset="56%" stop-color="#c96e35" stop-opacity="0.16"/>
            <stop offset="100%" stop-color="#7a3b14" stop-opacity="0"/>
          </radialGradient>
          <linearGradient id="${gMain}" x1="5" y1="5" x2="23" y2="23" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stop-color="#f7e2b2"/>
            <stop offset="48%" stop-color="#d99b42"/>
            <stop offset="100%" stop-color="#c96e35"/>
          </linearGradient>
        </defs>
        <circle cx="14" cy="14" r="13" fill="url(#${gBg})"/>
        <circle cx="14" cy="14" r="8.6" stroke="#c96e35" stroke-opacity="0.42" stroke-width="1" stroke-dasharray="2.4 2.4"/>
        <path d="M14 3.2L16.1 9.5L22.2 6.4L18.4 12.1L24.8 14L18.4 15.9L22.2 21.6L16.1 18.5L14 24.8L11.9 18.5L5.8 21.6L9.6 15.9L3.2 14L9.6 12.1L5.8 6.4L11.9 9.5L14 3.2Z" fill="url(#${gMain})" fill-opacity="0.26" stroke="url(#${gMain})" stroke-width="1.25" stroke-linejoin="round"/>
        <circle cx="14" cy="14" r="3.3" fill="#d99b42" stroke="#f7e2b2" stroke-width="0.95"/>
        <circle cx="14" cy="14" r="1.3" fill="#fff7e2"/>
      </svg>`;
    }

    // 2. Herald / Storm / Chaos / Void — Muted PoE 2 Breach Amethyst Storm Crest
    if (k.includes("herald") || k.includes("thunder") || k.includes("storm") || k.includes("attune") || k.includes("volatile") || k.includes("catalyst") || k.includes("void") || k.includes("chaos") || k.includes("curse") || k.includes("hex")) {
      return `<svg class="omen-skill-emblem is-violet" viewBox="0 0 28 28" width="28" height="28" fill="none" aria-hidden="true">
        <defs>
          <radialGradient id="${gBg}" cx="50%" cy="52%" r="50%">
            <stop offset="0%" stop-color="#9d7ce0" stop-opacity="0.40"/>
            <stop offset="56%" stop-color="#7c5ec2" stop-opacity="0.16"/>
            <stop offset="100%" stop-color="#4c3582" stop-opacity="0"/>
          </radialGradient>
          <linearGradient id="${gMain}" x1="7" y1="5" x2="21" y2="24" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stop-color="#e5dbfa"/>
            <stop offset="48%" stop-color="#b392eb"/>
            <stop offset="100%" stop-color="#8766cc"/>
          </linearGradient>
        </defs>
        <circle cx="14" cy="14" r="13" fill="url(#${gBg})"/>
        <path d="M8.4 14.8H6.9a3.1 3.1 0 0 1-.4-6.15A4.6 4.6 0 0 1 15.2 6.8a4.1 4.1 0 0 1 6.7 2.5A2.85 2.85 0 0 1 21.1 14.8h-2.1" fill="#9d7ce0" fill-opacity="0.20" stroke="#c8b3f2" stroke-width="1.25" stroke-linecap="round" stroke-linejoin="round"/>
        <path d="M15.4 10.2L10.3 17.1h3.9l-1.5 6.8L18.9 15.6h-4l.5-5.4Z" fill="url(#${gMain})" stroke="#efe8fc" stroke-opacity="0.82" stroke-width="0.85" stroke-linejoin="round"/>
        <circle cx="7.4" cy="19.6" r="1" fill="#c8b3f2"/>
        <circle cx="21.4" cy="18.2" r="0.9" fill="#9d7ce0"/>
      </svg>`;
    }

    // 3. Galvanic / Lightning / Arc / Spark — PoE 2 Mana Sapphire & Lightning Bolt
    if (k.includes("galvanic") || k.includes("lightning") || k.includes("arc") || k.includes("spark") || k.includes("chain") || k.includes("shock")) {
      return `<svg class="omen-skill-emblem is-cyan" viewBox="0 0 28 28" width="28" height="28" fill="none" aria-hidden="true">
        <defs>
          <radialGradient id="${gBg}" cx="50%" cy="50%" r="50%">
            <stop offset="0%" stop-color="#5b9ee6" stop-opacity="0.42"/>
            <stop offset="56%" stop-color="#3568a6" stop-opacity="0.16"/>
            <stop offset="100%" stop-color="#1c3b61" stop-opacity="0"/>
          </radialGradient>
          <linearGradient id="${gMain}" x1="5" y1="4" x2="23" y2="24" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stop-color="#e3effc"/>
            <stop offset="46%" stop-color="#84bafa"/>
            <stop offset="100%" stop-color="#5b9ee6"/>
          </linearGradient>
        </defs>
        <circle cx="14" cy="14" r="13" fill="url(#${gBg})"/>
        <path d="M17.2 3.8L8.4 14.3h5.1L11.2 24.2L20.4 12.8h-5.2l2-9Z" fill="url(#${gMain})" fill-opacity="0.32" stroke="url(#${gMain})" stroke-width="1.35" stroke-linejoin="round"/>
        <path d="M18.6 10.6L23.2 8.2M9.2 17.2L4.8 19.6M16.2 18.8L20.8 21.2" stroke="#84bafa" stroke-width="1.15" stroke-linecap="round"/>
        <circle cx="14" cy="13.8" r="1.4" fill="#eef5fc"/>
      </svg>`;
    }

    // 4. Voltaic Mark / Sniper / Crit / Cold — PoE 2 Sapphire Reticle
    if (k.includes("voltaic") || k.includes("mark") || k.includes("reticle") || k.includes("target") || k.includes("sniper") || k.includes("blurred") || k.includes("crit") || k.includes("frost") || k.includes("cold") || k.includes("ice")) {
      return `<svg class="omen-skill-emblem is-cyan" viewBox="0 0 28 28" width="28" height="28" fill="none" aria-hidden="true">
        <defs>
          <radialGradient id="${gBg}" cx="50%" cy="50%" r="50%">
            <stop offset="0%" stop-color="#5b9ee6" stop-opacity="0.40"/>
            <stop offset="58%" stop-color="#3568a6" stop-opacity="0.16"/>
            <stop offset="100%" stop-color="#1c3b61" stop-opacity="0"/>
          </radialGradient>
          <linearGradient id="${gMain}" x1="4" y1="4" x2="24" y2="24" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stop-color="#d7e8fc"/>
            <stop offset="50%" stop-color="#84bafa"/>
            <stop offset="100%" stop-color="#437cc2"/>
          </linearGradient>
        </defs>
        <circle cx="14" cy="14" r="13" fill="url(#${gBg})"/>
        <circle cx="14" cy="14" r="8.8" stroke="url(#${gMain})" stroke-width="1.35"/>
        <circle cx="14" cy="14" r="4.6" fill="#0b111c" stroke="#84bafa" stroke-width="1.15"/>
        <path d="M14 2.8v4.2M14 21v4.2M2.8 14h4.2M21 14h4.2" stroke="#b3d3fa" stroke-width="1.35" stroke-linecap="round"/>
        <path d="M7.2 7.2l2.1 2.1M20.8 20.8l-2.1-2.1M20.8 7.2l-2.1 2.1M7.2 20.8l2.1-2.1" stroke="#5b9ee6" stroke-opacity="0.60" stroke-width="1" stroke-linecap="round"/>
        <circle cx="14" cy="14" r="1.7" fill="#e8c57b"/>
      </svg>`;
    }

    // 5. Wind Dancer / Evasion / Dexterity — PoE 2 Dex Emerald & Antique Gold Tempest
    if (k.includes("wind") || k.includes("dancer") || k.includes("gale") || k.includes("evasion") || k.includes("tailwind") || k.includes("mobility") || k.includes("tempest") || k.includes("poison") || k.includes("toxic")) {
      return `<svg class="omen-skill-emblem is-emerald" viewBox="0 0 28 28" width="28" height="28" fill="none" aria-hidden="true">
        <defs>
          <radialGradient id="${gBg}" cx="50%" cy="50%" r="50%">
            <stop offset="0%" stop-color="#48a870" stop-opacity="0.38"/>
            <stop offset="56%" stop-color="#c89e4f" stop-opacity="0.14"/>
            <stop offset="100%" stop-color="#1c4a30" stop-opacity="0"/>
          </radialGradient>
          <linearGradient id="${gMain}" x1="4" y1="5" x2="24" y2="23" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stop-color="#e8c57b"/>
            <stop offset="50%" stop-color="#72cf98"/>
            <stop offset="100%" stop-color="#48a870"/>
          </linearGradient>
        </defs>
        <circle cx="14" cy="14" r="13" fill="url(#${gBg})"/>
        <path d="M6.4 11.4C7.7 6.8 12.6 4.4 17.3 5.8c4.4 1.3 6.8 6 5.4 10.4-1.1 3.5-4.7 5.6-8.4 4.8" stroke="url(#${gMain})" stroke-width="1.6" stroke-linecap="round"/>
        <path d="M21.6 16.6C20.3 21.2 15.4 23.6 10.7 22.2c-4.4-1.3-6.8-6-5.4-10.4 1.1-3.5 4.7-5.6 8.4-4.8" stroke="#72cf98" stroke-opacity="0.72" stroke-width="1.3" stroke-linecap="round"/>
        <path d="M10.5 14a3.5 3.5 0 1 1 5.9 2.5" stroke="#e8c57b" stroke-width="1.25" stroke-linecap="round"/>
        <circle cx="14" cy="14" r="1.6" fill="#f4e2b8"/>
      </svg>`;
    }

    // 6. Efficiency / Mana / Leech / Sustain — PoE 2 Mana Sapphire Prism
    if (k.includes("efficiency") || k.includes("mana") || k.includes("prism") || k.includes("leech") || k.includes("oom") || k.includes("sustain") || k.includes("inspir")) {
      return `<svg class="omen-skill-emblem is-cyan" viewBox="0 0 28 28" width="28" height="28" fill="none" aria-hidden="true">
        <defs>
          <radialGradient id="${gBg}" cx="50%" cy="50%" r="50%">
            <stop offset="0%" stop-color="#5b9ee6" stop-opacity="0.40"/>
            <stop offset="56%" stop-color="#3568a6" stop-opacity="0.16"/>
            <stop offset="100%" stop-color="#1c3b61" stop-opacity="0"/>
          </radialGradient>
          <linearGradient id="${gMain}" x1="7" y1="4" x2="21" y2="24" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stop-color="#dcebfb"/>
            <stop offset="46%" stop-color="#84bafa"/>
            <stop offset="100%" stop-color="#4882c7"/>
          </linearGradient>
        </defs>
        <circle cx="14" cy="14" r="13" fill="url(#${gBg})"/>
        <path d="M14 3.5L22.2 14L14 24.5L5.8 14L14 3.5Z" fill="url(#${gMain})" fill-opacity="0.26" stroke="url(#${gMain})" stroke-width="1.35" stroke-linejoin="round"/>
        <path d="M14 3.5L17.4 14L14 24.5M14 3.5L10.6 14L14 24.5M5.8 14h16.4" stroke="#b9d7fa" stroke-opacity="0.68" stroke-width="0.95" stroke-linejoin="round"/>
        <circle cx="14" cy="14" r="1.7" fill="#eef5fc"/>
      </svg>`;
    }

    // 7. Clarity / Spirit / Aura / Buff — PoE 2 Spirit Gold & Amethyst Orb
    if (k.includes("clarity") || k.includes("spirit") || k.includes("aura") || k.includes("buff") || k.includes("vitality") || k.includes("precision") || k.includes("discipline")) {
      return `<svg class="omen-skill-emblem is-violet" viewBox="0 0 28 28" width="28" height="28" fill="none" aria-hidden="true">
        <defs>
          <radialGradient id="${gBg}" cx="50%" cy="50%" r="50%">
            <stop offset="0%" stop-color="#9d7ce0" stop-opacity="0.42"/>
            <stop offset="54%" stop-color="#5b9ee6" stop-opacity="0.16"/>
            <stop offset="100%" stop-color="#3a2966" stop-opacity="0"/>
          </radialGradient>
          <radialGradient id="${gGlow}" cx="44%" cy="38%" r="58%">
            <stop offset="0%" stop-color="#f2ecfc"/>
            <stop offset="36%" stop-color="#b392eb"/>
            <stop offset="76%" stop-color="#7657b8"/>
            <stop offset="100%" stop-color="#3a2866"/>
          </radialGradient>
        </defs>
        <circle cx="14" cy="14" r="13" fill="url(#${gBg})"/>
        <circle cx="14" cy="14" r="9.4" stroke="#c89e4f" stroke-opacity="0.46" stroke-width="1" stroke-dasharray="3 2.5"/>
        <circle cx="14" cy="14" r="6.3" fill="url(#${gGlow})" stroke="#d9ccf5" stroke-opacity="0.82" stroke-width="1.1"/>
        <path d="M14 6.2L15.3 12.7L21.8 14L15.3 15.3L14 21.8L12.7 15.3L6.2 14L12.7 12.7L14 6.2Z" fill="#f7e6bf" fill-opacity="0.88"/>
      </svg>`;
    }

    // 8. Rapid Shot / Crossbow / Bow Volley — Burnished Wraeclast Gold
    if (k.includes("rapid") || k.includes("crossbow") || k.includes("bolt") || k.includes("salvo") || k.includes("reload") || k.includes("ballista") || k.includes("shot") || k.includes("ammo") || k.includes("clear") || k.includes("arrow")) {
      return `<svg class="omen-skill-emblem is-gold" viewBox="0 0 28 28" width="28" height="28" fill="none" aria-hidden="true">
        <defs>
          <radialGradient id="${gBg}" cx="50%" cy="50%" r="50%">
            <stop offset="0%" stop-color="#e8c57b" stop-opacity="0.40"/>
            <stop offset="56%" stop-color="#c89e4f" stop-opacity="0.16"/>
            <stop offset="100%" stop-color="#6b4e1e" stop-opacity="0"/>
          </radialGradient>
          <linearGradient id="${gMain}" x1="5" y1="23" x2="23" y2="5" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stop-color="#9e7834"/>
            <stop offset="54%" stop-color="#e8c57b"/>
            <stop offset="100%" stop-color="#fff4d6"/>
          </linearGradient>
        </defs>
        <circle cx="14" cy="14" r="13" fill="url(#${gBg})"/>
        <path d="M5.5 22.5L21.6 6.4" stroke="url(#${gMain})" stroke-width="2.1" stroke-linecap="round"/>
        <path d="M16.4 6.2L22.2 5.8L21.8 11.6L19.6 8.4L16.4 6.2Z" fill="#fff4d6" stroke="#e8c57b" stroke-width="0.7" stroke-linejoin="round"/>
        <path d="M4.6 16.4L14.2 6.8" stroke="#e8c57b" stroke-opacity="0.78" stroke-width="1.35" stroke-linecap="round"/>
        <path d="M11.6 23.4L21.2 13.8" stroke="#e8c57b" stroke-opacity="0.78" stroke-width="1.35" stroke-linecap="round"/>
        <path d="M11.5 6.8h3v3M18.5 13.8h3v3" stroke="#f5dfa9" stroke-width="1.05" stroke-linecap="round" stroke-linejoin="round"/>
        <circle cx="6.2" cy="21.8" r="1.2" fill="#f5dfa9"/>
        <circle cx="9.6" cy="21.4" r="0.8" fill="#c89e4f"/>
      </svg>`;
    }

    // 9. Life / Strength / Slam / Bleed / Fire — PoE 2 Str Crimson Crest
    if (k.includes("slam") || k.includes("sunder") || k.includes("bleed") || k.includes("blood") || k.includes("rage") || k.includes("molten") || k.includes("fire") || k.includes("ignite") || k.includes("hammer") || k.includes("warcry")) {
      return `<svg class="omen-skill-emblem is-crimson" viewBox="0 0 28 28" width="28" height="28" fill="none" aria-hidden="true">
        <defs>
          <radialGradient id="${gBg}" cx="50%" cy="50%" r="50%">
            <stop offset="0%" stop-color="#c94a4a" stop-opacity="0.42"/>
            <stop offset="56%" stop-color="#8c2c2c" stop-opacity="0.16"/>
            <stop offset="100%" stop-color="#4d1515" stop-opacity="0"/>
          </radialGradient>
          <linearGradient id="${gMain}" x1="5" y1="4" x2="23" y2="24" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stop-color="#f5c2c2"/>
            <stop offset="48%" stop-color="#e87a7a"/>
            <stop offset="100%" stop-color="#c94a4a"/>
          </linearGradient>
        </defs>
        <circle cx="14" cy="14" r="13" fill="url(#${gBg})"/>
        <path d="M14 4.2L22 10.5L19.2 21.8H8.8L6 10.5L14 4.2Z" fill="url(#${gMain})" fill-opacity="0.22" stroke="url(#${gMain})" stroke-width="1.35" stroke-linejoin="round"/>
        <path d="M14 8.2L17.8 14L14 19.8L10.2 14L14 8.2Z" fill="#c94a4a" fill-opacity="0.34" stroke="#e8c57b" stroke-width="0.95" stroke-linejoin="round"/>
        <circle cx="14" cy="14" r="1.5" fill="#fff0f0"/>
      </svg>`;
    }

    // 10. Default — Forged Wraeclast Gold & Sapphire Diamond Sigil
    return `<svg class="omen-skill-emblem is-default" viewBox="0 0 28 28" width="28" height="28" fill="none" aria-hidden="true">
      <defs>
        <radialGradient id="${gBg}" cx="50%" cy="50%" r="50%">
          <stop offset="0%" stop-color="#c89e4f" stop-opacity="0.32"/>
          <stop offset="55%" stop-color="#5b9ee6" stop-opacity="0.14"/>
          <stop offset="100%" stop-color="#0a0c10" stop-opacity="0"/>
        </radialGradient>
        <linearGradient id="${gMain}" x1="5" y1="4" x2="23" y2="24" gradientUnits="userSpaceOnUse">
          <stop offset="0%" stop-color="#e8c57b"/>
          <stop offset="55%" stop-color="#c89e4f"/>
          <stop offset="100%" stop-color="#5b9ee6"/>
        </linearGradient>
      </defs>
      <circle cx="14" cy="14" r="13" fill="url(#${gBg})"/>
      <circle cx="14" cy="14" r="9.4" stroke="#c89e4f" stroke-opacity="0.40" stroke-width="0.95" stroke-dasharray="2.5 3"/>
      <path d="M14 4.4L21.4 14L14 23.6L6.6 14L14 4.4Z" fill="#0d1018" fill-opacity="0.78" stroke="url(#${gMain})" stroke-width="1.35" stroke-linejoin="round"/>
      <path d="M14 8.6L17.6 14L14 19.4L10.4 14L14 8.6Z" fill="#5b9ee6" fill-opacity="0.20" stroke="#e8c57b" stroke-width="0.95" stroke-linejoin="round"/>
      <circle cx="14" cy="14" r="1.6" fill="#f7e6bf"/>
    </svg>`;
  }

  // Inline Crisp Economy Sparkline SVG with soft area gradient fill & NaN/Inf guards
  function sparklineSvg(points, isUp, w = 84, h = 24) {
    const width = Number.isFinite(Number(w)) && Number(w) > 8 ? Number(w) : 84;
    const height = Number.isFinite(Number(h)) && Number(h) > 8 ? Number(h) : 24;
    const clean = Array.isArray(points)
      ? points.map(Number).filter((n) => Number.isFinite(n))
      : [];

    if (clean.length < 2) {
      const midY = (height / 2).toFixed(1);
      return `<svg class="sparkline-svg" width="${width}" height="${height}" viewBox="0 0 ${width} ${height}" fill="none" aria-hidden="true"><line x1="2" y1="${midY}" x2="${width - 2}" y2="${midY}" stroke="rgba(169,180,199,0.35)" stroke-width="1.25" stroke-dasharray="2 3"/></svg>`;
    }

    const rising = typeof isUp === "boolean" ? isUp : clean[clean.length - 1] >= clean[0];
    const stroke = rising ? "#48a870" : "#c94a4a";
    const glowStop = rising ? "#72cf98" : "#e87a7a";
    const gId = nextId("omenSpk");

    let min = clean[0];
    let max = clean[0];
    for (let i = 1; i < clean.length; i++) {
      if (clean[i] < min) min = clean[i];
      if (clean[i] > max) max = clean[i];
    }
    const span = max - min;
    const padX = 2.5;
    const padY = 3.5;
    const innerW = Math.max(1, width - padX * 2);
    const innerH = Math.max(1, height - padY * 2);

    const coords = clean.map((v, idx) => {
      const x = padX + (idx / (clean.length - 1)) * innerW;
      const norm = span > 1e-9 ? (v - min) / span : 0.5;
      const y = padY + (1 - norm) * innerH;
      return [Number(x.toFixed(2)), Number(y.toFixed(2))];
    });

    const linePts = coords.map(([x, y]) => `${x},${y}`).join(" ");
    const first = coords[0];
    const last = coords[coords.length - 1];
    const areaPath = `M ${first[0]} ${height - 1} L ${coords.map(([x, y]) => `${x} ${y}`).join(" L ")} L ${last[0]} ${height - 1} Z`;

    return `<svg class="sparkline-svg" width="${width}" height="${height}" viewBox="0 0 ${width} ${height}" fill="none" aria-hidden="true">
      <defs>
        <linearGradient id="${gId}" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stop-color="${glowStop}" stop-opacity="0.30"/>
          <stop offset="100%" stop-color="${stroke}" stop-opacity="0"/>
        </linearGradient>
      </defs>
      <path d="${areaPath}" fill="url(#${gId})"/>
      <polyline points="${linePts}" stroke="${stroke}" stroke-width="1.65" stroke-linecap="round" stroke-linejoin="round"/>
      <circle cx="${last[0]}" cy="${last[1]}" r="2.2" fill="${stroke}"/>
    </svg>`;
  }

  const ICONS_LIB = {
    crest: brandCrest(),
    brandCrest,
    astrolabeBackdrop,
    emotionCrystal,
    oilVial,
    skillEmblem,
    sparklineSvg,

    // Burnished Gold Amulet & Boss Rotation Crest Micro-Icons
    amulet: `<svg class="ico-sm" viewBox="0 0 24 24" fill="none" aria-hidden="true">
      <path d="M7.5 3.5c1.5 5 3.2 7.5 4.5 7.5s3-2.5 4.5-7.5" stroke="#c89e4f" stroke-width="1.4" stroke-linecap="round"/>
      <path d="M12 11l4.2 5L12 21l-4.2-5L12 11z" fill="rgba(200,158,79,0.22)" stroke="#e8c57b" stroke-width="1.4" stroke-linejoin="round"/>
      <circle cx="12" cy="16" r="1.3" fill="#5b9ee6"/>
    </svg>`,
    rotationCrest: `<svg class="ico-sm" viewBox="0 0 24 24" fill="none" aria-hidden="true">
      <path d="M4.5 9.2L8.2 12L12 5.2L15.8 12L19.5 9.2L18 18.2H6L4.5 9.2Z" fill="rgba(200,158,79,0.18)" stroke="#e8c57b" stroke-width="1.4" stroke-linejoin="round"/>
      <circle cx="12" cy="14.2" r="1.4" fill="#c89e4f"/>
    </svg>`,

    // Forged Brass Telemetry Crosshair
    telemetryCrosshair: `<svg class="ico-telemetry" viewBox="0 0 28 28" fill="none" aria-hidden="true">
      <circle cx="14" cy="14" r="9.5" stroke="#c89e4f" stroke-width="1.45"/>
      <circle cx="14" cy="14" r="4.2" stroke="#e8c57b" stroke-width="1.15"/>
      <path d="M14 2.2v4.3M14 21.5v4.3M2.2 14h4.3M21.5 14h4.3" stroke="#e8c57b" stroke-width="1.45" stroke-linecap="round"/>
      <circle cx="14" cy="14" r="1.5" fill="#5b9ee6"/>
    </svg>`,

    divider: `<div class="wf-divider" aria-hidden="true"><span class="wf-div-line"></span><svg viewBox="0 0 24 12" width="24" height="12" fill="none"><path d="M2 6L12 1.5L22 6L12 10.5Z" fill="#0d1018" stroke="#c89e4f" stroke-opacity="0.72" stroke-width="1.1"/><circle cx="12" cy="6" r="1.5" fill="#e8c57b"/></svg><span class="wf-div-line"></span></div>`,

    coin: svg(`<circle cx="12" cy="12" r="8.5" fill="rgba(200,158,79,0.16)" stroke="#c89e4f"/><circle cx="12" cy="12" r="5" stroke="#e8c57b" stroke-width="1.1"/><path d="M12 9v6M10 11l2-2 2 2" stroke="#e8c57b"/>`, "ico-sm"),

    sync: svg(`<path d="M20 11a8 8 0 0 0-14.3-4.6L4 8"/><path d="M4 4v4h4"/><path d="M4 13a8 8 0 0 0 14.3 4.6L20 16"/><path d="M20 20v-4h-4"/>`, "ico-sm"),
    hud: svg(`<rect x="3" y="4" width="18" height="14" rx="2"/><path d="M7 14h10M8 20h8M12 18v2"/>`, "ico-sm"),
    trade: svg(`<path d="M7 17L17 7M10 7h7v7"/>`, "ico-xs"),
    lock: svg(`<rect x="6" y="11" width="12" height="9" rx="1.5"/><path d="M9 11V8a3 3 0 0 1 6 0v3"/>`, "ico-slot"),

    // Crisp 12px/14px Vector UI Primitives (Zero Emojis / Zero Dingbats)
    gear: svg(`<circle cx="12" cy="12" r="3.2"/><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 0 1-4 0v-.09a1.65 1.65 0 0 0-1-1.51 1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 0 1 0-4h.09a1.65 1.65 0 0 0 1.51-1 1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 0 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9c.26.6.85 1 1.51 1H21a2 2 0 0 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z"/>`, "ico-inline-sm"),
    craft: svg(`<path d="M14.7 6.3a1 1 0 0 0 0 1.4l1.6 1.6a1 1 0 0 0 1.4 0l3-3a6 6 0 0 1-7.8 7.8l-6.4 6.4a2 2 0 1 1-2.8-2.8l6.4-6.4a6 6 0 0 1 7.8-7.8l-3.2 2.8z"/>`, "ico-inline"),
    warn: svg(`<path d="M10.3 3.9L1.8 18.2A1.8 1.8 0 0 0 3.4 21h17.2a1.8 1.8 0 0 0 1.6-2.8L13.7 3.9a1.9 1.9 0 0 0-3.4 0z"/><path d="M12 9.2v4.6M12 17.2h.01"/>`, "ico-inline"),
    star: `<svg class="ico-inline" viewBox="0 0 24 24" fill="currentColor" stroke="none" aria-hidden="true"><path d="M12 2.5l2.8 6 6.5.8-4.8 4.5 1.3 6.5L12 17.1 6.2 20.3l1.3-6.5-4.8-4.5 6.5-.8L12 2.5z"/></svg>`,
    play: `<svg class="ico-inline" viewBox="0 0 24 24" fill="currentColor" stroke="none" aria-hidden="true"><path d="M6.5 4.8L19.5 12L6.5 19.2V4.8Z"/></svg>`,
    recenter: svg(`<circle cx="12" cy="12" r="6.5"/><circle cx="12" cy="12" r="2"/><path d="M12 2.5v3M12 18.5v3M2.5 12h3M18.5 12h3"/>`, "ico-inline-sm"),
    check: svg(`<path d="M20 6L9 17l-5-5"/>`, "ico-inline"),
    x: svg(`<path d="M18 6L6 18M6 6l12 12"/>`, "ico-inline"),
    volumeOn: svg(`<path d="M11 5L6 9H3v6h3l5 4V5z"/><path d="M15.5 8.5a5 5 0 0 1 0 7"/><path d="M18.8 5.8a9 9 0 0 1 0 12.4"/>`, "ico-inline-sm"),
    volumeOff: svg(`<path d="M11 5L6 9H3v6h3l5 4V5z"/><path d="M22 9l-6 6M16 9l6 6"/>`, "ico-inline-sm"),
    arrowUp: svg(`<path d="M12 19V5M6 11l6-6 6 6"/>`, "ico-inline"),
    scissors: svg(`<circle cx="6" cy="6" r="2.8"/><circle cx="6" cy="18" r="2.8"/><path d="M20 4L8.2 15.8M14.5 14.5L20 20M8.2 8.2L12 12"/>`, "ico-inline"),
    clock: svg(`<circle cx="12" cy="12" r="8.5"/><path d="M12 7.5V12l3 2"/>`, "ico-inline"),
    lockSm: svg(`<rect x="5" y="11" width="14" height="10" rx="2"/><path d="M8 11V7.8a4 4 0 0 1 8 0V11"/>`, "ico-inline"),
    refresh: svg(`<path d="M20 11a8 8 0 0 0-14.3-4.6L4 8"/><path d="M4 4v4h4"/><path d="M4 13a8 8 0 0 0 14.3 4.6L20 16"/><path d="M20 20v-4h-4"/>`, "ico-inline"),
    search: svg(`<circle cx="11" cy="11" r="7"/><path d="M20 20l-3.8-3.8"/>`, "ico-inline"),
    spark: svg(`<path d="M12 3l2.2 6.2L20.5 12l-6.3 2.8L12 21l-2.2-6.2L3.5 12l6.3-2.8L12 3z"/>`, "ico-inline"),
    info: svg(`<circle cx="12" cy="12" r="9"/><path d="M12 10.5v5.5M12 7.5h.01"/>`, "ico-inline"),
    shieldCheck: svg(`<path d="M12 3l7.5 3v6c0 4.6-3.1 8-7.5 9.5C7.6 20 4.5 16.6 4.5 12V6L12 3z"/><path d="M8.8 12.2l2.2 2.2 4.4-4.6"/>`, "ico-inline"),
    wrench: svg(`<path d="M14.7 6.3a1 1 0 0 0 0 1.4l1.6 1.6a1 1 0 0 0 1.4 0l3.1-3.1a5.5 5.5 0 0 1-7.4 7.4l-6.6 6.6a1.8 1.8 0 1 1-2.5-2.5l6.6-6.6a5.5 5.5 0 0 1 7.4-7.4l-3.6 2.6z"/>`, "ico-inline"),
    gem: svg(`<path d="M12 3l7.5 9L12 21 4.5 12 12 3z"/><path d="M12 3l3 9-3 9-3-9 3-9z"/>`, "ico-inline"),
    temple: svg(`<path d="M12 3l9 9-9 9-9-9 9-9z"/><path d="M12 7.5L16.5 12 12 16.5 7.5 12 12 7.5z"/><path d="M12 3v4.5M12 16.5V21M3 12h4.5M16.5 12H21"/>`, "ico-inline"),
    camera: svg(`<path d="M4 7.5h3l1.6-2.5h6.8L17 7.5h3a1.8 1.8 0 0 1 1.8 1.8v9.2A1.8 1.8 0 0 1 20 20.3H4a1.8 1.8 0 0 1-1.8-1.8V9.3A1.8 1.8 0 0 1 4 7.5z"/><circle cx="12" cy="13.8" r="3.4"/>`, "ico-inline"),
    shield: svg(`<path d="M12 3l7.5 3v6c0 4.6-3.1 8-7.5 9.5C7.6 20 4.5 16.6 4.5 12V6L12 3z"/><path d="M12 8v8M8.8 11.2L12 8l3.2 3.2"/>`, "ico-inline"),
    skull: svg(`<path d="M5.2 11.2a6.8 6.8 0 1 1 13.6 0c0 2.5-1.2 4.3-2.6 5.3v2.3a1 1 0 0 1-1 1H8.8a1 1 0 0 1-1-1v-2.3c-1.4-1-2.6-2.8-2.6-5.3z"/><circle cx="9.4" cy="11.2" r="1.3" fill="currentColor" stroke="none"/><circle cx="14.6" cy="11.2" r="1.3" fill="currentColor" stroke="none"/><path d="M10.5 19.8v-2.3M13.5 19.8v-2.3"/>`, "ico-inline"),
    stop: svg(`<path d="M8.1 3h7.8L21 8.1v7.8L15.9 21H8.1L3 15.9V8.1L8.1 3z"/><path d="M8.5 12h7"/>`, "ico-inline"),
    compass: svg(`<circle cx="12" cy="12" r="8.8"/><path d="M12 3.2v3M12 17.8v3M3.2 12h3M17.8 12h3"/><path d="M15.4 8.6l-2.1 4.7-4.7 2.1 2.1-4.7 4.7-2.1z"/>`, "ico-inline"),
    cart: svg(`<path d="M4 6h2.2l2.1 9.5a1.4 1.4 0 0 0 1.37 1.1h7.6a1.4 1.4 0 0 0 1.36-1.06L20.2 9H7.2"/><circle cx="10.2" cy="20" r="1.4"/><circle cx="17.2" cy="20" r="1.4"/>`, "ico-inline"),
    unlock: svg(`<rect x="5" y="11" width="14" height="10" rx="2"/><path d="M8 11V7.8a4 4 0 0 1 7.6-1.7"/>`, "ico-inline"),

    // Authentic PoE 2 Elemental & Stat Icons
    fire: `<svg class="ico-stat" viewBox="0 0 20 20" fill="none" aria-hidden="true"><path d="M10.8 2.2c.4 2.7-1.7 4-2.1 5.8-.3 1.4.7 2.2 1.5 2.2 1.2 0 2-1.4 2.2-2.7 1.9 1.6 3.1 3.7 3.1 5.9 0 3-2.5 5.1-5.5 5.1S4.5 16.4 4.5 13.4c0-3.3 2.4-6.4 6.3-11.2z" fill="#c96e35" stroke="#e8a974" stroke-width="1"/></svg>`,
    cold: `<svg class="ico-stat" viewBox="0 0 20 20" fill="none" aria-hidden="true"><path d="M10 2.5v15M3.5 6.2l13 7.6M16.5 6.2l-13 7.6M8.2 4.3L10 6l1.8-1.7M8.2 15.7L10 14l1.8 1.7" stroke="#5b9ee6" stroke-width="1.45" stroke-linecap="round"/></svg>`,
    light: `<svg class="ico-stat" viewBox="0 0 20 20" fill="none" aria-hidden="true"><path d="M11.6 2.2L5.2 11h4.6l-1.4 6.8L14.8 9h-4.6l1.4-6.8z" fill="#e8c57b" stroke="#f5dfa9" stroke-width="0.9" stroke-linejoin="round"/></svg>`,
    chaos: `<svg class="ico-stat" viewBox="0 0 20 20" fill="none" aria-hidden="true"><circle cx="10" cy="10" r="6.5" stroke="#9d7ce0" stroke-width="1.5"/><path d="M10 6.2a3.8 3.8 0 1 1-3.3 5.7M7.5 8.5l5 3" stroke="#b392eb" stroke-width="1.35" stroke-linecap="round"/></svg>`,
    spirit: `<svg class="ico-stat" viewBox="0 0 20 20" fill="none" aria-hidden="true"><circle cx="10" cy="10" r="6" fill="rgba(200,158,79,0.16)" stroke="#c89e4f" stroke-width="1.3"/><path d="M10 5.2l1.6 3.2 3.2 1.6-3.2 1.6L10 14.8l-1.6-3.2L5.2 10l3.2-1.6L10 5.2z" fill="#e8c57b"/></svg>`,
    boot: `<svg class="ico-stat" viewBox="0 0 20 20" fill="none" aria-hidden="true"><path d="M6.5 4.2h4.2v6.3l4.6 1.8c.7.3 1.2 1 1.2 1.8v1.4H5.2v-2.8l1.3-8.5z" fill="rgba(200,158,79,0.18)" stroke="#c89e4f" stroke-width="1.3" stroke-linejoin="round"/></svg>`,

    // Paperdoll Slot Silhouettes (authentic PoE 2 inventory shapes)
    slots: {
      Weapon: `<svg class="slot-art" viewBox="0 0 48 84" fill="none" aria-hidden="true">
        <path d="M24 10v64M11 28c6-7 20-7 26 0M11 28l13 13 13-13M19 66l5 8 5-8M21 16h6" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"/>
        <path d="M15 26l9 5 9-5" stroke="currentColor" stroke-width="1.1" opacity="0.65"/>
      </svg>`,
      Helm: `<svg class="slot-art" viewBox="0 0 48 48" fill="none" aria-hidden="true">
        <path d="M12 26c0-8.5 5.2-14 12-14s12 5.5 12 14v8l-5 4H17l-5-4v-8z" stroke="currentColor" stroke-width="1.6"/>
        <path d="M24 12v18M14 25h20" stroke="currentColor" stroke-width="1.2" opacity="0.65"/>
      </svg>`,
      Amulet: `<svg class="slot-art" viewBox="0 0 40 40" fill="none" aria-hidden="true">
        <path d="M11 9c2 8 6 12 9 12s7-4 9-12" stroke="currentColor" stroke-width="1.4"/>
        <path d="M20 21l5 6-5 6-5-6 5-6z" fill="rgba(200,158,79,0.18)" stroke="currentColor" stroke-width="1.5"/>
      </svg>`,
      BodyArmour: `<svg class="slot-art" viewBox="0 0 56 76" fill="none" aria-hidden="true">
        <path d="M18 12l-9 7 4 12 5-3v36h20V28l5 3 4-12-9-7-5 5h-10l-5-5z" stroke="currentColor" stroke-width="1.6" stroke-linejoin="round"/>
        <path d="M28 17v47M18 35h20" stroke="currentColor" stroke-width="1.1" opacity="0.55"/>
      </svg>`,
      Gloves: `<svg class="slot-art" viewBox="0 0 48 48" fill="none" aria-hidden="true">
        <path d="M15 26V14a2 2 0 0 1 4 0v7m0-9a2 2 0 0 1 4 0v9m0-8a2 2 0 0 1 4 0v8m0-5a2 2 0 0 1 4 0v12c0 6-4 10-10 10h-2c-4.5 0-8-3.5-8-8v-5l4-3z" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round"/>
      </svg>`,
      Boots: `<svg class="slot-art" viewBox="0 0 48 48" fill="none" aria-hidden="true">
        <path d="M16 11h10v15l10 4c1.5.6 2.5 2 2.5 3.6V37H13v-7l3-19z" stroke="currentColor" stroke-width="1.6" stroke-linejoin="round"/>
        <path d="M13 32h25" stroke="currentColor" stroke-width="1.1" opacity="0.6"/>
      </svg>`,
      Ring1: `<svg class="slot-art" viewBox="0 0 40 40" fill="none" aria-hidden="true">
        <circle cx="20" cy="22" r="9.5" stroke="currentColor" stroke-width="1.8"/>
        <path d="M16 12l4-4 4 4-4 3-4-3z" fill="rgba(200,158,79,0.22)" stroke="currentColor" stroke-width="1.3"/>
      </svg>`,
      Ring2: `<svg class="slot-art" viewBox="0 0 40 40" fill="none" aria-hidden="true">
        <circle cx="20" cy="22" r="9.5" stroke="currentColor" stroke-width="1.8"/>
        <path d="M16 12l4-4 4 4-4 3-4-3z" fill="rgba(200,158,79,0.22)" stroke="currentColor" stroke-width="1.3"/>
      </svg>`,
      Ring3: `<svg class="slot-art" viewBox="0 0 40 40" fill="none" aria-hidden="true">
        <circle cx="20" cy="22" r="9.5" stroke="currentColor" stroke-width="1.8"/>
        <path d="M16 12l4-4 4 4-4 3-4-3z" fill="rgba(200,158,79,0.22)" stroke="currentColor" stroke-width="1.3"/>
      </svg>`,
      Weapon2: `<svg class="slot-art" viewBox="0 0 48 64" fill="none" aria-hidden="true">
        <path d="M24 8L40 15v17c0 12-7 19.5-16 24C15 51.5 8 44 8 32V15L24 8z" stroke="currentColor" stroke-width="1.65" stroke-linejoin="round"/>
        <path d="M24 14v36M14 28h20" stroke="currentColor" stroke-width="1.15" opacity="0.6"/>
      </svg>`,
      Belt: `<svg class="slot-art" viewBox="0 0 64 34" fill="none" aria-hidden="true">
        <rect x="6" y="11" width="52" height="12" rx="2" stroke="currentColor" stroke-width="1.6"/>
        <rect x="25" y="8" width="14" height="18" rx="2" fill="#0d1018" stroke="currentColor" stroke-width="1.7"/>
        <circle cx="32" cy="17" r="2" fill="currentColor"/>
      </svg>`,
      Flask1: `<svg class="slot-art" viewBox="0 0 36 44" fill="none" aria-hidden="true">
        <path d="M14 6h8v5l6 9v14a4 4 0 0 1-4 4H12a4 4 0 0 1-4-4V20l6-9V6z" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round"/>
        <path d="M10 24h16" stroke="#c94a4a" stroke-width="1.45"/>
      </svg>`,
      Flask2: `<svg class="slot-art" viewBox="0 0 36 44" fill="none" aria-hidden="true">
        <path d="M14 6h8v5l6 9v14a4 4 0 0 1-4 4H12a4 4 0 0 1-4-4V20l6-9V6z" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round"/>
        <path d="M10 24h16" stroke="#5b9ee6" stroke-width="1.45"/>
      </svg>`,
      Charms: `<svg class="slot-art" viewBox="0 0 48 36" fill="none" aria-hidden="true">
        <path d="M19 6h10v4l5 6v12a3 3 0 0 1-3 3H17a3 3 0 0 1-3-3V16l5-6V6z" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round"/>
        <path d="M17 21h14" stroke="currentColor" stroke-width="1.1" opacity="0.65"/>
      </svg>`,
      Charm2: `<svg class="slot-art" viewBox="0 0 48 36" fill="none" aria-hidden="true">
        <path d="M19 6h10v4l5 6v12a3 3 0 0 1-3 3H17a3 3 0 0 1-3-3V16l5-6V6z" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round"/>
        <path d="M17 21h14" stroke="currentColor" stroke-width="1.1" opacity="0.65"/>
      </svg>`,
      Charm3: `<svg class="slot-art" viewBox="0 0 48 36" fill="none" aria-hidden="true">
        <path d="M19 6h10v4l5 6v12a3 3 0 0 1-3 3H17a3 3 0 0 1-3-3V16l5-6V6z" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round"/>
        <path d="M17 21h14" stroke="currentColor" stroke-width="1.1" opacity="0.65"/>
      </svg>`,
      Charm4: `<svg class="slot-art" viewBox="0 0 48 36" fill="none" aria-hidden="true">
        <path d="M19 6h10v4l5 6v12a3 3 0 0 1-3 3H17a3 3 0 0 1-3-3V16l5-6V6z" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round"/>
        <path d="M17 21h14" stroke="currentColor" stroke-width="1.1" opacity="0.65"/>
      </svg>`,
      Charm5: `<svg class="slot-art" viewBox="0 0 48 36" fill="none" aria-hidden="true">
        <path d="M19 6h10v4l5 6v12a3 3 0 0 1-3 3H17a3 3 0 0 1-3-3V16l5-6V6z" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round"/>
        <path d="M17 21h14" stroke="currentColor" stroke-width="1.1" opacity="0.65"/>
      </svg>`,
      Charm6: `<svg class="slot-art" viewBox="0 0 48 36" fill="none" aria-hidden="true">
        <path d="M19 6h10v4l5 6v12a3 3 0 0 1-3 3H17a3 3 0 0 1-3-3V16l5-6V6z" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round"/>
        <path d="M17 21h14" stroke="currentColor" stroke-width="1.1" opacity="0.65"/>
      </svg>`,
      Jewel: `<svg class="slot-art" viewBox="0 0 36 36" fill="none" aria-hidden="true">
        <path d="M18 4l12 14-12 14L6 18 18 4z" fill="rgba(91,158,230,0.14)" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round"/>
        <path d="M18 9l7 9-7 9-7-9 7-9z" stroke="currentColor" stroke-width="1" opacity="0.65"/>
      </svg>`
    },

    // Distilled Emotion Crystal Housing (replaces cartoon vials cleanly across all views)
    vial(name) {
      const safeTitle = escAttr(name || "");
      return `<div class="anoint-vial" title="${safeTitle}">${emotionCrystal(name)}</div>`;
    }
  };

  window.ARC_ICONS = ICONS_LIB;
  window.ICONS = ICONS_LIB;
  window.OMEN_ICONS = ICONS_LIB;
})();
