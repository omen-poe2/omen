/* ==========================================================================
   Omen — Real PoE 2 Skill Atlas & Item Art Engine
   ========================================================================== */
(() => {
  "use strict";
  window.OmenModules = window.OmenModules || {};

  window.OmenModules.createArtEngine = function createArtEngine(ctx) {
    let poe2SkillAtlas = null;
    let poe2ItemArtMap = null;
    let poe2ArtManifestsRequested = false;

    function loadPoe2ArtManifests() {
      if (poe2ArtManifestsRequested) return;
      poe2ArtManifestsRequested = true;
      const triggerLightRerender = () => {
        try {
          if (ctx.state.activeTab === "skills") ctx.renderPobSkillsManager(true);
          else if (ctx.state.activeTab === "gear") ctx.renderGear();
          else if (ctx.state.activeTab === "overview") ctx.renderOverview();
        } catch (_) {}
      };
      fetch("./assets/skill_atlas.json", { cache: "force-cache" })
        .then(r => (r && r.ok ? r.json() : null))
        .then(data => {
          if (data && data.map && typeof data.map === "object") {
            poe2SkillAtlas = data;
            triggerLightRerender();
          }
        })
        .catch(() => {});
      fetch("./assets/item_art_map.json", { cache: "force-cache" })
        .then(r => (r && r.ok ? r.json() : null))
        .then(data => {
          if (data && (data.items || data.supports)) {
            poe2ItemArtMap = data;
            triggerLightRerender();
          }
        })
        .catch(() => {});
    }

    function isAllowedRemoteArtUrl(url) {
      if (!url || typeof url !== "string") return false;
      const t = url.trim();
      return /^https:\/\/(?:cdn\.poe2db\.tw|web\.poecdn\.com)\//i.test(t);
    }

    function proxyArtUrl(url) {
      if (!isAllowedRemoteArtUrl(url)) return "";
      const clean = url.trim();
      if (ctx.isLocalBridge || ctx.isTauriApp) {
        const prefix = ctx.API_BASE || (ctx.isTauriApp ? "http://127.0.0.1:8765" : "");
        return `${prefix}/api/art/proxy?url=${encodeURIComponent(clean)}`;
      }
      return clean;
    }

    function normalizeArtKey(raw) {
      return String(raw || "")
        .trim()
        .toLowerCase()
        .replace(/[\u2018\u2019]/g, "'")
        .replace(/\s+/g, " ");
    }

    const SKILL_ATLAS_ALIASES = {
      "galvanic shards": "galvanic rounds",
      "shockburst rounds": "shockburst shards",
      "bind spectre": "spectre: {0}",
      "raise spectre": "spectre: {0}",
      "companion": "tame beast"
    };

    function lookupSkillAtlasIdx(name) {
      if (!poe2SkillAtlas || !poe2SkillAtlas.map || !name) return -1;
      const map = poe2SkillAtlas.map;
      const lo = normalizeArtKey(name);
      if (!lo) return -1;
      const tries = [lo];
      if (/^spectre\s*:/i.test(lo)) {
        tries.push("spectre: {0}", "bind spectre", "raise spectre");
      } else if (/^companion\s*:/i.test(lo)) {
        tries.push("tame beast");
      }
      if (SKILL_ATLAS_ALIASES[lo]) tries.push(SKILL_ATLAS_ALIASES[lo]);
      const noParen = lo.replace(/\s*\([^)]*\)\s*/g, " ").trim();
      if (noParen && noParen !== lo) tries.push(noParen);
      const noGem = noParen.replace(/\s+(?:skill|gem)$/i, "").trim();
      if (noGem && noGem !== noParen) tries.push(noGem);
      const noRoman = noGem.replace(/\s+(?:i{1,3}|iv|v)$/i, "").trim();
      if (noRoman && noRoman !== noGem) tries.push(noRoman);
      if (SKILL_ATLAS_ALIASES[noRoman]) tries.push(SKILL_ATLAS_ALIASES[noRoman]);
      tries.push(`load ${noGem}`);
      for (let i = 0; i < tries.length; i++) {
        const k = tries[i];
        if (k && Object.prototype.hasOwnProperty.call(map, k)) {
          const idx = Number(map[k]);
          if (Number.isInteger(idx) && idx >= 0) return idx;
        }
      }
      return -1;
    }

    function lookupSupportArtPath(name) {
      if (!poe2ItemArtMap || !poe2ItemArtMap.supports || !name) return "";
      const sups = poe2ItemArtMap.supports;
      const lo = normalizeArtKey(name);
      if (!lo) return "";
      const noSup = lo.replace(/\s+support$/i, "").trim();
      const noRoman = noSup.replace(/\s+(?:i{1,3}|iv|v)$/i, "").trim();
      const tries = [lo, noSup, noRoman, `${noRoman} i`, `${noSup} support`];
      for (let i = 0; i < tries.length; i++) {
        const k = tries[i];
        if (k && typeof sups[k] === "string" && sups[k]) return sups[k];
      }
      return "";
    }

    function renderSkillGemArt(name, sizePx = 28, isSupport = false, fallbackHtml = "") {
      const s = Math.max(12, Math.round(Number(sizePx) || 28));
      if (isSupport) {
        const rel = lookupSupportArtPath(name);
        if (!rel) return "";
        const cdn = (poe2ItemArtMap && poe2ItemArtMap.cdnPrefix) || "https://cdn.poe2db.tw/image/";
        const fullUrl = /^https?:\/\//i.test(rel) ? rel : `${cdn}${rel.replace(/^\/+/, "")}`;
        const src = proxyArtUrl(fullUrl);
        if (!src) return "";
        if (fallbackHtml) {
          return `<img class="poe2-sup-art" src="${ctx.escHtml(src)}" width="${s}" height="${s}" style="width:${s}px;height:${s}px;" loading="lazy" alt="" onerror="this.style.display='none';if(this.nextElementSibling)this.nextElementSibling.style.display='';" /><span class="art-fallback" style="display:none;">${fallbackHtml}</span>`;
        }
        return `<img class="poe2-sup-art" src="${ctx.escHtml(src)}" width="${s}" height="${s}" style="width:${s}px;height:${s}px;" loading="lazy" alt="" onerror="this.style.display='none'" />`;
      }
      const idx = lookupSkillAtlasIdx(name);
      if (idx < 0 || !poe2SkillAtlas) return "";
      const cols = Number(poe2SkillAtlas.cols) || 24;
      const rows = Number(poe2SkillAtlas.rows) || 25;
      const col = idx % cols;
      const row = Math.floor(idx / cols);
      return `<span class="poe2-skill-art" style="width:${s}px;height:${s}px;background-image:url('./assets/skill_atlas.png');background-size:${cols * s}px ${rows * s}px;background-position:-${col * s}px -${row * s}px;" aria-hidden="true"></span>`;
    }

    function renderSupportGemVisual(name, sizePx = 18, orbExtraStyle = "") {
      const orbCls = typeof ctx.gemColorOrbClass === "function" ? ctx.gemColorOrbClass(name) : "orb-w";
      const styleAttr = orbExtraStyle ? ` style="${orbExtraStyle}"` : "";
      const fallbackOrb = `<span class="socket-orb ${orbCls}"${styleAttr}></span>`;
      const supImg = renderSkillGemArt(name, sizePx, true, fallbackOrb);
      return supImg || fallbackOrb;
    }

    function resolveSkillMedallionVisual(name, sizePx = 32, fallbackRole = "default") {
      const atlasHtml = renderSkillGemArt(name, sizePx, false);
      if (atlasHtml) return atlasHtml;
      const icons = window.ICONS || window.ARC_ICONS || {};
      const fallbackHtml = typeof icons.skillEmblem === "function"
        ? icons.skillEmblem(name || fallbackRole || "default")
        : `<span>${ctx.escHtml(String(name || "?").slice(0, 2).toUpperCase())}</span>`;
      const supHtml = renderSkillGemArt(name, sizePx, true, fallbackHtml);
      if (supHtml) return supHtml;
      return fallbackHtml;
    }

    function lookupItemArtPath(rawName) {
      if (!poe2ItemArtMap || !poe2ItemArtMap.items || !rawName) return "";
      const items = poe2ItemArtMap.items;
      const lo = normalizeArtKey(rawName);
      if (!lo) return "";
      const strippedPrefix = lo.replace(/^(?:superior|exceptional|corrupted|sanctified|mirrored|synthesised|fractured|runeforged|runemastered)\s+/i, "").trim();
      const tries = [lo, strippedPrefix];
      const strippedRuneforge = strippedPrefix.replace(/^(?:runeforged|runemastered)\s+/i, "").trim();
      if (strippedRuneforge && strippedRuneforge !== strippedPrefix) tries.push(strippedRuneforge);
      const noTier = strippedPrefix.replace(/\s*\(tier\s*\d+\)\s*$/i, "").trim();
      if (noTier && noTier !== strippedPrefix) tries.push(noTier);
      const noRuneTier = strippedPrefix.replace(/^(?:lesser|greater)\s+/i, "").trim();
      if (noRuneTier && noRuneTier !== strippedPrefix) tries.push(noRuneTier);
      if (/^waystone\b/i.test(strippedPrefix)) {
        const tm = strippedPrefix.match(/tier\s*(\d+)/i);
        if (tm) tries.push(`waystone (tier ${tm[1]})`);
        tries.push("waystone (tier 1)");
      }
      const noJewelSuffix = strippedPrefix.replace(/\s+jewel$/i, "").trim();
      if (noJewelSuffix && noJewelSuffix !== strippedPrefix) tries.push(noJewelSuffix);
      // Also check apostrophe-stripped forms (e.g. "Alpha's Howl" -> "alphas howl" in item_art_map.json)
      const baseCount = tries.length;
      for (let i = 0; i < baseCount; i++) {
        const noApos = tries[i].replace(/'/g, "");
        if (noApos && noApos !== tries[i]) tries.push(noApos);
      }
      if (/\bsoul core\b/i.test(strippedPrefix)) {
        tries.push("atmohua's soul core of retreat");
      }
      for (let i = 0; i < tries.length; i++) {
        const k = tries[i];
        if (k && typeof items[k] === "string" && items[k]) return items[k];
      }
      return "";
    }

    function resolveRealItemArtUrl(name, baseName = "", explicitIconUrl = "") {
      if (isAllowedRemoteArtUrl(explicitIconUrl)) {
        return proxyArtUrl(explicitIconUrl);
      }
      const rel = lookupItemArtPath(name) || lookupItemArtPath(baseName);
      if (!rel) return "";
      const cdn = (poe2ItemArtMap && poe2ItemArtMap.cdnPrefix) || "https://cdn.poe2db.tw/image/";
      const fullUrl = /^https?:\/\//i.test(rel) ? rel : `${cdn}${rel.replace(/^\/+/, "")}`;
      return proxyArtUrl(fullUrl);
    }

    function renderItemArtImg(url, cls = "slot-item-img", fallbackHtml = "") {
      if (!url) return fallbackHtml;
      if (fallbackHtml) {
        return `<img class="${cls}" src="${ctx.escHtml(url)}" alt="" loading="lazy" onerror="this.style.display='none';if(this.nextElementSibling)this.nextElementSibling.style.display='';" /><span class="art-fallback" style="display:none;">${fallbackHtml}</span>`;
      }
      return `<img class="${cls}" src="${ctx.escHtml(url)}" alt="" loading="lazy" onerror="this.style.display='none'" />`;
    }

    function renderArtThumbFrame(url, sizeCls = "is-md") {
      if (!url) return "";
      return `<span class="art-thumb-frame ${sizeCls}"><img src="${ctx.escHtml(url)}" alt="" loading="lazy" onerror="if(this.parentElement)this.parentElement.style.display='none'" /></span>`;
    }

    return {
      loadPoe2ArtManifests,
      isAllowedRemoteArtUrl,
      proxyArtUrl,
      normalizeArtKey,
      lookupSkillAtlasIdx,
      lookupSupportArtPath,
      renderSkillGemArt,
      renderSupportGemVisual,
      resolveSkillMedallionVisual,
      lookupItemArtPath,
      resolveRealItemArtUrl,
      renderItemArtImg,
      renderArtThumbFrame
    };
  };
})();
