/* ==========================================================================
   ARC Overdrive v4 — Bespoke Wraeclast Forged SVG Icon & Silhouette Library
   Zero emojis, zero external CDNs — crisp vector ARPG iconography
   ========================================================================== */
window.ARC_ICONS = (() => {
  const svg = (d, cls = "ico", vb = "0 0 24 24") =>
    `<svg class="${cls}" viewBox="${vb}" fill="none" stroke="currentColor" stroke-width="1.65" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${d}</svg>`;

  return {
    crest: `<svg class="brand-crest" viewBox="0 0 32 32" fill="none" aria-hidden="true">
      <path d="M16 2.5L28 8v9.2c0 6.7-5 10.6-12 12.8C9 27.8 4 23.9 4 17.2V8L16 2.5z" fill="#171411" stroke="#c8a45d" stroke-width="1.5"/>
      <path d="M16 5.5L25 9.6v7.4c0 5.1-3.8 8.2-9 10-5.2-1.8-9-4.9-9-10V9.6L16 5.5z" stroke="#6f5a34" stroke-width="0.9"/>
      <path d="M10.5 11.5L21.5 20.5M21.5 11.5L10.5 20.5M16 8.5v15" stroke="#e5c687" stroke-width="1.6" stroke-linecap="round"/>
      <circle cx="16" cy="15.8" r="2.3" fill="#c8a45d"/>
    </svg>`,

    divider: `<div class="wf-divider" aria-hidden="true"><span class="wf-div-line"></span><svg viewBox="0 0 24 12" width="24" height="12" fill="none"><path d="M2 6L12 1.5L22 6L12 10.5Z" fill="#1a1714" stroke="#8a6f3f" stroke-width="1.1"/><circle cx="12" cy="6" r="1.6" fill="#c8a45d"/></svg><span class="wf-div-line"></span></div>`,

    coin: svg(`<circle cx="12" cy="12" r="8.5" fill="rgba(200,164,93,0.16)" stroke="#c8a45d"/><circle cx="12" cy="12" r="5" stroke="#c8a45d" stroke-width="1.1"/><path d="M12 9v6M10 11l2-2 2 2" stroke="#e5c687"/>`, "ico-sm"),

    sync: svg(`<path d="M20 11a8 8 0 0 0-14.3-4.6L4 8"/><path d="M4 4v4h4"/><path d="M4 13a8 8 0 0 0 14.3 4.6L20 16"/><path d="M20 20v-4h-4"/>`, "ico-sm"),
    hud: svg(`<rect x="3" y="4" width="18" height="14" rx="2"/><path d="M7 14h10M8 20h8M12 18v2"/>`, "ico-sm"),
    trade: svg(`<path d="M7 17L17 7M10 7h7v7"/>`, "ico-xs"),
    lock: svg(`<rect x="6" y="11" width="12" height="9" rx="1.5"/><path d="M9 11V8a3 3 0 0 1 6 0v3"/>`, "ico-slot"),

    // Elemental & Stat Icons
    fire: `<svg class="ico-stat" viewBox="0 0 20 20" fill="none" aria-hidden="true"><path d="M10.8 2.2c.4 2.7-1.7 4-2.1 5.8-.3 1.4.7 2.2 1.5 2.2 1.2 0 2-1.4 2.2-2.7 1.9 1.6 3.1 3.7 3.1 5.9 0 3-2.5 5.1-5.5 5.1S4.5 16.4 4.5 13.4c0-3.3 2.4-6.4 6.3-11.2z" fill="#c95a38" stroke="#f09a73" stroke-width="1"/></svg>`,
    cold: `<svg class="ico-stat" viewBox="0 0 20 20" fill="none" aria-hidden="true"><path d="M10 2.5v15M3.5 6.2l13 7.6M16.5 6.2l-13 7.6M8.2 4.3L10 6l1.8-1.7M8.2 15.7L10 14l1.8 1.7" stroke="#7fb3d9" stroke-width="1.4" stroke-linecap="round"/></svg>`,
    light: `<svg class="ico-stat" viewBox="0 0 20 20" fill="none" aria-hidden="true"><path d="M11.6 2.2L5.2 11h4.6l-1.4 6.8L14.8 9h-4.6l1.4-6.8z" fill="#d8be66" stroke="#f3e19c" stroke-width="0.9" stroke-linejoin="round"/></svg>`,
    chaos: `<svg class="ico-stat" viewBox="0 0 20 20" fill="none" aria-hidden="true"><circle cx="10" cy="10" r="6.5" stroke="#a86db5" stroke-width="1.5"/><path d="M10 6.2a3.8 3.8 0 1 1-3.3 5.7M7.5 8.5l5 3" stroke="#d099dc" stroke-width="1.3" stroke-linecap="round"/></svg>`,
    spirit: `<svg class="ico-stat" viewBox="0 0 20 20" fill="none" aria-hidden="true"><circle cx="10" cy="10" r="6" fill="rgba(229,198,135,0.18)" stroke="#e5c687" stroke-width="1.3"/><path d="M10 5.5l1.6 3.1 3.1 1.4-3.1 1.4L10 14.5l-1.6-3.1L5.3 10l3.1-1.4L10 5.5z" fill="#e5c687"/></svg>`,
    boot: `<svg class="ico-stat" viewBox="0 0 20 20" fill="none" aria-hidden="true"><path d="M6.5 4.2h4.2v6.3l4.6 1.8c.7.3 1.2 1 1.2 1.8v1.4H5.2v-2.8l1.3-8.5z" fill="rgba(200,164,93,0.16)" stroke="#c8a45d" stroke-width="1.3" stroke-linejoin="round"/></svg>`,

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
        <path d="M20 21l5 6-5 6-5-6 5-6z" fill="rgba(200,164,93,0.16)" stroke="currentColor" stroke-width="1.5"/>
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
        <path d="M16 12l4-4 4 4-4 3-4-3z" fill="rgba(200,164,93,0.22)" stroke="currentColor" stroke-width="1.3"/>
      </svg>`,
      Ring2: `<svg class="slot-art" viewBox="0 0 40 40" fill="none" aria-hidden="true">
        <circle cx="20" cy="22" r="9.5" stroke="currentColor" stroke-width="1.8"/>
        <path d="M16 12l4-4 4 4-4 3-4-3z" fill="rgba(200,164,93,0.22)" stroke="currentColor" stroke-width="1.3"/>
      </svg>`,
      Belt: `<svg class="slot-art" viewBox="0 0 64 34" fill="none" aria-hidden="true">
        <rect x="6" y="11" width="52" height="12" rx="2" stroke="currentColor" stroke-width="1.6"/>
        <rect x="25" y="8" width="14" height="18" rx="2" fill="#141210" stroke="currentColor" stroke-width="1.7"/>
        <circle cx="32" cy="17" r="2" fill="currentColor"/>
      </svg>`,
      Charms: `<svg class="slot-art" viewBox="0 0 48 36" fill="none" aria-hidden="true">
        <path d="M19 6h10v4l5 6v12a3 3 0 0 1-3 3H17a3 3 0 0 1-3-3V16l5-6V6z" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round"/>
        <path d="M17 21h14" stroke="currentColor" stroke-width="1.1" opacity="0.65"/>
      </svg>`
    },

    // Distilled Liquid Anoint Vials (colored by emotion!)
    vial(name) {
      const low = (name || "").toLowerCase();
      let fill = "#9f7aea", glow = "#d6bcfa";
      if (low.includes("ire") || low.includes("suffering")) { fill = "#b83b3b"; glow = "#f29494"; }
      else if (low.includes("guilt") || low.includes("greed") || low.includes("paranoia")) { fill = "#c8963e"; glow = "#f3d48c"; }
      else if (low.includes("envy") || low.includes("disgust")) { fill = "#4c9a6a"; glow = "#98dcb1"; }
      else if (low.includes("despair") || low.includes("fear") || low.includes("isolation")) { fill = "#6f64b8"; glow = "#bab2f2"; }
      else if (low.includes("distilled")) { fill = "#5a91b8"; glow = "#a9d4f2"; }
      return `<div class="anoint-vial" title="${(name || "").replace(/"/g, "&quot;")}">
        <svg viewBox="0 0 28 34" width="26" height="32" fill="none" aria-hidden="true">
          <rect x="10.5" y="2.5" width="7" height="3.5" rx="1" fill="#5c4932" stroke="#8a7048" stroke-width="0.9"/>
          <path d="M11 6h6v4.5l5.5 6.8a3.2 3.2 0 0 1 .7 2v8.2a3.5 3.5 0 0 1-3.5 3.5H8.3a3.5 3.5 0 0 1-3.5-3.5v-8.2a3.2 3.2 0 0 1 .7-2L11 10.5V6z" fill="#12100e" stroke="#6d5d48" stroke-width="1.2"/>
          <path d="M6.8 19.5h14.4v7.5a2 2 0 0 1-2 2H8.8a2 2 0 0 1-2-2v-7.5z" fill="${fill}" opacity="0.88"/>
          <path d="M7.5 19.5h13" stroke="${glow}" stroke-width="1.1"/>
        </svg>
      </div>`;
    }
  };
})();
