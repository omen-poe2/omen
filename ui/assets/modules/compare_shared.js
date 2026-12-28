/* ==========================================================================
   Omen — Shared Compare, Fair View, Verdict & Trade Filter Utilities
   Single source of truth for ui/assets/popup.js, ui/assets/modules/tab_gear.js,
   and Node unit tests (dual browser + CommonJS export).
   ========================================================================== */
(() => {
  "use strict";

  function fin(v, fallback = 0) {
    const n = Number(v);
    return Number.isFinite(n) ? n : fallback;
  }

  const SLOT_NORM_MAP = {
    "weapon 1": "weapon 1",
    "weapon": "weapon 1",
    "weapon1": "weapon 1",
    "main hand": "weapon 1",
    "weapon 2": "weapon 2",
    "weapon2": "weapon 2",
    "offhand": "weapon 2",
    "off hand": "weapon 2",
    "helmet": "helmet",
    "helm": "helmet",
    "body armour": "body armour",
    "bodyarmour": "body armour",
    "body": "body armour",
    "chest": "body armour",
    "gloves": "gloves",
    "boots": "boots",
    "amulet": "amulet",
    "belt": "belt",
    "ring 1": "ring 1",
    "ring1": "ring 1",
    "ring 2": "ring 2",
    "ring2": "ring 2",
    "ring 3": "ring 3",
    "ring3": "ring 3",
    "flask 1": "flask 1",
    "flask1": "flask 1",
    "flask 2": "flask 2",
    "flask2": "flask 2",
    "charm 1": "charm 1",
    "charm1": "charm 1",
    "charms": "charm 1",
    "charm 2": "charm 2",
    "charm2": "charm 2",
    "charm 3": "charm 3",
    "charm3": "charm 3",
    "charm 4": "charm 4",
    "charm4": "charm 4",
    "charm 5": "charm 5",
    "charm5": "charm 5",
    "charm 6": "charm 6",
    "charm6": "charm 6",
    "arm 1": "arm 1",
    "arm1": "arm 1",
    "arm 2": "arm 2",
    "arm2": "arm 2",
    "leg 1": "leg 1",
    "leg1": "leg 1",
    "leg 2": "leg 2",
    "leg2": "leg 2",
    "weapon 1 swap": "weapon 1 swap",
    "weapon 2 swap": "weapon 2 swap"
  };

  function normalizePobSlotKeyForMatch(slotName) {
    const s = String(slotName || "").trim().toLowerCase().replace(/\s+/g, " ");
    return SLOT_NORM_MAP[s] || s;
  }

  function isSelfEquippedSlot(cmp, slotName) {
    if (!cmp || !cmp.alreadyEquippedSlot || !slotName) return false;
    return normalizePobSlotKeyForMatch(cmp.alreadyEquippedSlot) === normalizePobSlotKeyForMatch(slotName);
  }

  function resolveFairCompareForSlot(cmp, slotName) {
    if (!cmp || !slotName) return null;
    const bySlot = cmp.fairCompareBySlot;
    if (bySlot && typeof bySlot === "object") {
      const exact = bySlot[slotName];
      if (exact && exact.delta) return exact;
      const wantNorm = normalizePobSlotKeyForMatch(slotName);
      for (const k of Object.keys(bySlot)) {
        if (normalizePobSlotKeyForMatch(k) === wantNorm && bySlot[k] && bySlot[k].delta) {
          return bySlot[k];
        }
      }
    }
    if (cmp.fairCompare && cmp.fairCompare.delta) {
      if (
        cmp.fairCompare.slotName === slotName ||
        normalizePobSlotKeyForMatch(cmp.fairCompare.slotName) === normalizePobSlotKeyForMatch(slotName)
      ) {
        return cmp.fairCompare;
      }
    }
    return null;
  }

  function isDpsWeaponSlot(slotName, parsedItem) {
    const sl = String(slotName || "");
    if (!/^Weapon/i.test(sl)) return false;
    const it = String(
      (parsedItem && (parsedItem.itemType || parsedItem.itemClass || parsedItem.baseName || parsedItem.base)) || ""
    );
    // Never treat Shields, Bucklers, Targes, Foci, or Sceptres as DPS weapons (matches compare.lua:2041; Quivers ARE offensive DPS offhands)
    if (/\b(?:shields?|bucklers?|targes?|focus(?:es)?|foci|sceptres?)\b/i.test(it)) return false;
    if (/^Weapon\s*2\b/i.test(sl) && !/\b(?:quivers?|wands?|maces?|swords?|axes?|daggers?|claws?|spears?|flails?|talismans?)\b/i.test(it)) {
      return false;
    }
    return true;
  }

  function effectiveDpsDelta(d) {
    if (!d) return 0;
    const hasBoss = d.bossDpsPct != null && Number.isFinite(Number(d.bossDpsPct));
    return hasBoss
      ? (fin(d.clearDpsPct, 0) * 0.65 + Number(d.bossDpsPct) * 0.35)
      : fin(d.clearDpsPct, 0);
  }

  function shouldAutoEnableFairView(rawDelta, fc, parsedItem, cmp = null) {
    if (!rawDelta || !fc || !fc.delta) return false;
    if (isSelfEquippedSlot(cmp, rawDelta.slotName)) return false;
    const d = fc.delta;
    const fairIsDpsWeapon = isDpsWeaponSlot(fc.slotName || rawDelta.slotName, parsedItem);
    const clearGain = fin(d.clearDpsPct, 0) - fin(rawDelta.clearDpsPct, 0);
    const bossGain = (d.bossDpsPct != null && rawDelta.bossDpsPct != null)
      ? (fin(d.bossDpsPct, 0) - fin(rawDelta.bossDpsPct, 0))
      : 0;
    const ehpGain = fin(d.ehpPct, 0) - fin(rawDelta.ehpPct, 0);
    return Boolean(
      /UPGRADE/i.test(d.verdict || "") &&
      fin(d.compositeScore, 0) >= -3.0 &&
      (!fairIsDpsWeapon || effectiveDpsDelta(d) >= -1.5) && (
        !/UPGRADE/i.test(rawDelta.verdict || "") ||
        clearGain >= 5 ||
        bossGain >= 5 ||
        ehpGain >= 5
      )
    );
  }

  function formatFairSummary(fc, opts = {}) {
    if (!fc) return opts && opts.fallback ? String(opts.fallback) : "";
    const parts = [];
    const compactQ = Boolean(opts && opts.compactQuality);
    if (fc.addedQuality > 0) {
      parts.push(compactQ ? `+${fc.simulatedQuality}%Q` : `+${fc.simulatedQuality}% Q`);
    }
    if (Array.isArray(fc.addedRunes) && fc.addedRunes.length) {
      const counts = new Map();
      fc.addedRunes.forEach(r => counts.set(r, (counts.get(r) || 0) + 1));
      const compactRunes = [...counts.entries()].map(([rn, c]) => (c > 1 ? `${c}× ${rn}` : rn)).join(" + ");
      parts.push(fc.replacedPreSocketed ? `Re-socket ${compactRunes}` : compactRunes);
    }
    if (fc.copiedAnoint) parts.push(`Anoint: ${fc.copiedAnoint}`);
    if (fc.copiedCatalyst && fc.simulatedCatalystQuality > 0) {
      parts.push(`+${fc.simulatedCatalystQuality}% ${fc.copiedCatalyst} Catalyst`);
    }
    return parts.join(" + ") || (opts && opts.fallback ? String(opts.fallback) : "");
  }

  function isDeltaBlocked(deltaObj) {
    if (!deltaObj) return false;
    return String(deltaObj.verdict || "").toUpperCase() === "BLOCKED"
      || Boolean(
        deltaObj.hasLevelBlocker ||
        deltaObj.hasAttrBlocker ||
        deltaObj.hasSpiritBlocker ||
        deltaObj.hasManaBlocker ||
        deltaObj.disablesMainSkill
      );
  }

  function buildDeltaWarnings(deltaObj, rawDelta = null) {
    if (!deltaObj && !rawDelta) return [];
    const active = deltaObj || rawDelta;
    const rawBlk = Boolean(rawDelta && isDeltaBlocked(rawDelta));
    const warningsList = [];
    const pushUnique = (msg) => {
      const m = String(msg || "").trim();
      if (!m || /not simulated by pob2|unparsed mod/i.test(m)) return;
      if (!warningsList.some(w => w.toLowerCase() === m.toLowerCase())) {
        warningsList.push(m);
      }
    };
    if (active && Array.isArray(active.warnings)) active.warnings.forEach(pushUnique);
    if (rawBlk && rawDelta && rawDelta !== active && Array.isArray(rawDelta.warnings)) {
      rawDelta.warnings.forEach(pushUnique);
    }
    const hasLike = (re) => warningsList.some(w => re.test(String(w || "")));
    if (((active && active.hasLevelBlocker) || (rawDelta && rawDelta.hasLevelBlocker)) && !hasLike(/level|lvl/i)) {
      warningsList.push("Character level is too low to equip this item");
    }
    if (((active && active.hasAttrBlocker) || (rawDelta && rawDelta.hasAttrBlocker)) && !hasLike(/str|dex|int|attribute|requirement/i)) {
      warningsList.push("Insufficient Attributes (STR/DEX/INT) to equip");
    }
    if (((active && active.hasSpiritBlocker) || (rawDelta && rawDelta.hasSpiritBlocker)) && !hasLike(/spirit/i)) {
      warningsList.push("Spirit overcap — persistent buff would be disabled");
    }
    if (((active && active.hasManaBlocker) || (rawDelta && rawDelta.hasManaBlocker)) && !hasLike(/mana/i)) {
      warningsList.push("Mana reservation exceeds max Mana");
    }
    if (((active && active.disablesMainSkill) || (rawDelta && rawDelta.disablesMainSkill)) && !hasLike(/main skill|disable/i)) {
      warningsList.push("Weapon type incompatible with your active main skill");
    }
    if (((active && active.unequipsOffhand) || (rawBlk && rawDelta && rawDelta.unequipsOffhand)) && !hasLike(/offhand|weapon 2|2h/i)) {
      warningsList.push("Two-handed weapon unequips your current Offhand");
    }
    if (((active && active.breaksResistCap) || (rawBlk && rawDelta && rawDelta.breaksResistCap)) && !hasLike(/resist|cap/i)) {
      warningsList.push("Swap drops an elemental resistance below cap");
    }
    return warningsList;
  }

  function buildUnparsedModsNotice(deltaObj, parsedItem) {
    const count = Math.max(
      fin(deltaObj && deltaObj.unparsedModCount, 0),
      fin(parsedItem && parsedItem.unparsedModCount, 0)
    );
    if (count <= 0) return "";
    const unparsedNames = Array.isArray(parsedItem && parsedItem.modLines)
      ? parsedItem.modLines
          .filter(m => m && m.parsed === false && m.line && !/^\s*(Grants Skill:|Allocates\b|Corrupted|Mirrored|Unidentified)/i.test(m.line))
          .map(m => String(m.line).trim())
          .filter(Boolean)
      : [];
    if (unparsedNames.length) {
      const shown = unparsedNames.slice(0, 2).map(s => `"${s}"`).join("; ");
      const extra = unparsedNames.length > 2 ? ` (+${unparsedNames.length - 2} more)` : "";
      return `Not simulated by PoB2: ${shown}${extra} — verify manually`;
    }
    return `${count} unparsed mod${count === 1 ? "" : "s"} — verify manually`;
  }

  function isUnidentifiedCompare(rawDelta, parsedItem, rawText = "") {
    if (String((rawDelta && rawDelta.verdict) || "").toUpperCase() === "UNIDENTIFIED") return true;
    if (parsedItem && parsedItem.unidentified) return true;
    if (rawText && /^Unidentified$/im.test(String(rawText))) return true;
    return false;
  }

  function prettyVerdict(v) {
    return String(v || "INSPECTED").replace(/_/g, " ");
  }

  function verdictColor(v, palette = "app") {
    const up = String(v || "").toUpperCase();
    if (palette === "popup") {
      if (up === "UPGRADE" || up === "POTENTIAL_UPGRADE" || up === "DPS_UPGRADE" || up === "SURVIVAL_UPGRADE" || up === "SAFE") {
        return "#6bc490";
      }
      if (up === "DOWNGRADE" || up === "BRICK" || up === "BLOCKED") return "#df7878";
      if (up === "ACTIVE_BUFF" || up === "UTILITY") return "#8ab4e6";
      if (up === "CAUTION" || up === "UNIDENTIFIED") return "#e6b973";
      return "#e0c793";
    }
    if (up === "UPGRADE" || up === "POTENTIAL_UPGRADE" || up === "DPS_UPGRADE" || up === "SURVIVAL_UPGRADE" || up === "SAFE") {
      return "#34d399";
    }
    if (up === "DOWNGRADE" || up === "BRICK" || up === "BLOCKED") return "#f87171";
    if (up === "ACTIVE_BUFF" || up === "UTILITY") return "#60a5fa";
    return "#f5b942";
  }

  function resolveCompareVerdict(rawDelta, activeDelta, opts = {}) {
    const delta = activeDelta || rawDelta || {};
    const raw = rawDelta || delta;
    const palette = opts.palette || "app";
    const isSelfEquipped = Boolean(
      opts.isSelfEquipped || (opts.cmp && raw && isSelfEquippedSlot(opts.cmp, raw.slotName))
    );
    const usingFair = opts.usingFair != null
      ? Boolean(opts.usingFair)
      : Boolean(activeDelta && rawDelta && activeDelta !== rawDelta);

    const rawVerdictUp = String((raw && raw.verdict) || "").toUpperCase();
    const verdictUp = String((delta && delta.verdict) || "").toUpperCase();
    const rawIsBlocked = isDeltaBlocked(raw);
    const isBlockedView = isDeltaBlocked(delta);
    const equipBlocked = rawIsBlocked || isBlockedView;
    const isDowngrade = verdictUp === "DOWNGRADE";
    const isBuffItem = Boolean(delta && delta.isBuffItem) || verdictUp === "ACTIVE_BUFF" || verdictUp === "UTILITY";
    const isPotentialUpgrade = Boolean(
      !isSelfEquipped &&
      !isBlockedView &&
      !isDowngrade &&
      !isBuffItem &&
      usingFair &&
      /UPGRADE/i.test(verdictUp) &&
      !/UPGRADE/i.test(rawVerdictUp)
    );
    const isTrueNonBlockedUpgrade = Boolean(
      !isSelfEquipped &&
      !equipBlocked &&
      !isDowngrade &&
      !isBuffItem &&
      /^(UPGRADE|POTENTIAL_UPGRADE|DPS_UPGRADE|SURVIVAL_UPGRADE)$/i.test(verdictUp)
    );

    let code = verdictUp || "INSPECTED";
    let label = prettyVerdict(delta && delta.verdict);
    if (isSelfEquipped) {
      code = "EQUIPPED";
      label = "EQUIPPED";
    } else if (isBlockedView) {
      code = "BLOCKED";
      label = opts.blockedLabel || "BLOCKED";
    } else if (isDowngrade) {
      code = "DOWNGRADE";
      label = "DOWNGRADE";
    } else if (isBuffItem) {
      if (verdictUp === "UTILITY") {
        code = "UTILITY";
        label = "UTILITY";
      } else {
        code = "ACTIVE_BUFF";
        label = "ACTIVE BUFF";
      }
    } else if (isPotentialUpgrade) {
      code = "POTENTIAL_UPGRADE";
      label = "POTENTIAL UPGRADE";
    }

    let color;
    if (isSelfEquipped) {
      color = palette === "popup" ? "#e0c793" : "var(--gold-bright)";
    } else if (isBlockedView) {
      color = verdictColor("BLOCKED", palette);
    } else if (!isDowngrade && isBuffItem && verdictUp === "SIDEGRADE") {
      color = verdictColor("ACTIVE_BUFF", palette);
    } else {
      color = verdictColor(delta && delta.verdict, palette);
    }

    return {
      code,
      label,
      color,
      isSelfEquipped,
      rawIsBlocked,
      isBlockedView,
      equipBlocked,
      isDowngrade,
      isBuffItem,
      isPotentialUpgrade,
      isTrueNonBlockedUpgrade,
      usingFair
    };
  }

  function fmtSignedPct(v) {
    const n = fin(v, 0);
    return `${n >= 0 ? "+" : ""}${n.toFixed(1)}%`;
  }

  function fmtSignedInt(v) {
    const n = Math.round(fin(v, 0));
    return `${n >= 0 ? "+" : ""}${n}`;
  }

  function formatDeltaHeadlineBits(d) {
    if (!d) return [];
    const bits = [];
    const clear = fin(d.clearDpsPct, 0);
    const hasClear = Math.abs(clear) >= 0.05;
    const hasBoss = d.bossDpsPct != null && Number.isFinite(Number(d.bossDpsPct)) && Math.abs(Number(d.bossDpsPct)) >= 0.05;
    if (hasClear && hasBoss) {
      bits.push(`${fmtSignedPct(clear)} Clear`);
      bits.push(`${fmtSignedPct(d.bossDpsPct)} Boss`);
    } else if (hasClear) {
      bits.push(`${fmtSignedPct(clear)} DPS`);
    } else if (hasBoss) {
      bits.push(`${fmtSignedPct(d.bossDpsPct)} Boss DPS`);
    }
    const ehp = fin(d.ehpPct, 0);
    if (Math.abs(ehp) >= 0.05) bits.push(`${fmtSignedPct(ehp)} eHP`);
    return bits;
  }

  function defaultBoundForMod(m, rangeMode = "relaxed") {
    if (!m) return { min: null, max: null, val: "", sign: "≥", lbl: "" };
    const isMax = Boolean(m.boundIsMax);
    const sign = isMax ? "≤" : "≥";
    if (rangeMode === "any") {
      return { min: null, max: null, val: "", sign, lbl: "Any" };
    }
    if (isMax) {
      const mx = rangeMode === "exact" ? m.maxExact : (m.maxRelaxed != null ? m.maxRelaxed : m.maxExact);
      const hasMx = mx != null && Number.isFinite(Number(mx));
      return {
        min: null,
        max: hasMx ? Number(mx) : null,
        val: hasMx ? String(mx) : "",
        sign: "≤",
        lbl: hasMx ? `≤${mx}` : ""
      };
    }
    const mn = rangeMode === "exact" ? m.minExact : (m.minRelaxed != null ? m.minRelaxed : m.minExact);
    const hasMn = mn != null && Number.isFinite(Number(mn));
    return {
      min: hasMn ? Number(mn) : null,
      max: null,
      val: hasMn ? String(mn) : "",
      sign: "≥",
      lbl: hasMn ? `≥${mn}` : ""
    };
  }

  function hasNumericBound(m) {
    return Boolean(m && (m.minExact != null || m.minRelaxed != null || m.maxExact != null || m.maxRelaxed != null));
  }

  function resolveEqFilterMin(ed, rangeMode = "relaxed") {
    // Choosing "Any" MUST NOT wipe checked equipment filters (Sockets/ES/DPS/Spirit)!
    if (!ed) return null;
    if (rangeMode === "exact") {
      return ed.minExact != null ? ed.minExact : (ed.minRelaxed != null ? ed.minRelaxed : null);
    }
    return ed.minRelaxed != null ? ed.minRelaxed : (ed.minExact != null ? ed.minExact : null);
  }

  function formatRelativeAge(ts) {
    if (ts == null || ts === "") return "";
    let ms;
    if (typeof ts === "number") {
      if (!Number.isFinite(ts) || ts <= 0) return "";
      ms = ts < 1e12 ? ts * 1000 : ts;
    } else {
      const asNum = Number(ts);
      if (Number.isFinite(asNum) && asNum > 0) {
        ms = asNum < 1e12 ? asNum * 1000 : asNum;
      } else {
        ms = Date.parse(String(ts));
      }
    }
    if (!Number.isFinite(ms) || ms <= 0) return "";
    const diffSec = Math.max(0, Math.floor((Date.now() - ms) / 1000));
    if (diffSec < 60) return `${diffSec}s ago`;
    const mins = Math.floor(diffSec / 60);
    if (mins < 60) return `${mins}m ago`;
    const hrs = Math.floor(mins / 60);
    if (hrs < 24) return `${hrs}h ago`;
    return `${Math.floor(hrs / 24)}d ago`;
  }

  function normalizeQuickListPrefix(rawTag, mode) {
    const tag = String(rawTag || "").trim();
    if (!tag) return "";
    if (/^~(?:b\/o|price)\s+/i.test(tag)) {
      return tag.replace(/^~(?:b\/o|price)\s+/i, `${mode} `);
    }
    return `${mode} ${tag}`;
  }

  function synthesizeQuickTagFromDisplay(displayStr, mode) {
    const s = String(displayStr || "").trim();
    if (!s) return "";
    const m = s.match(/(\d+(?:\.\d+)?)\s*(divine|div|exalted|ex|chaos|c|alch|regal|vaal|annul)/i);
    if (!m) return "";
    const curLo = m[2].toLowerCase();
    const curSlug = curLo.startsWith("div") ? "divine"
      : (curLo.startsWith("ex") ? "exalted"
        : (curLo === "c" || curLo.startsWith("ch") ? "chaos" : curLo));
    return `${mode} ${m[1]} ${curSlug}`;
  }

  function buildQuickListBoTag(priceStrOrObj, opts = {}) {
    const mode = (opts && opts.mode === "~price") ? "~price" : "~b/o";
    if (opts && opts.rawTag && String(opts.rawTag).trim()) {
      return normalizeQuickListPrefix(opts.rawTag, mode);
    }
    if (priceStrOrObj == null) return "";
    if (typeof priceStrOrObj === "string") {
      const s = priceStrOrObj.trim();
      if (!s) return "";
      if (/^~(?:b\/o|price)\s+/i.test(s)) return normalizeQuickListPrefix(s, mode);
      return synthesizeQuickTagFromDisplay(s, mode);
    }
    if (typeof priceStrOrObj === "object") {
      const entry = priceStrOrObj;
      const directTag = entry.fairTag || entry.quickListTag || entry.boNote || entry.buyoutNote || "";
      if (String(directTag).trim()) {
        return normalizeQuickListPrefix(directTag, mode);
      }
      const disp = String(
        entry.fairDisplay || entry.priceDisplay || entry.medianPriceDisplay || entry.minPriceDisplay || ""
      ).trim();
      const fromDisp = synthesizeQuickTagFromDisplay(disp, mode);
      if (fromDisp) return fromDisp;

      const divVal = Number(entry.divinePrice ?? entry.priceDiv ?? entry.medianDiv ?? 0);
      if (Number.isFinite(divVal) && divVal >= 1) {
        const clean = divVal >= 10 ? Math.round(divVal) : Number(divVal.toFixed(1));
        return `${mode} ${clean} divine`;
      }
      const exVal = Number(
        entry.fairEx ?? entry.fastEx ?? entry.exaltedPrice ?? entry.priceEx ?? entry.medianEx ?? entry.minEx ?? 0
      );
      if (Number.isFinite(exVal) && exVal > 0) {
        const clean = exVal >= 10 ? Math.round(exVal) : Number(exVal.toFixed(1));
        return `${mode} ${clean} exalted`;
      }
    }
    return "";
  }

  function parseStackQty(raw) {
    if (raw == null || raw === "") return 1;
    if (typeof raw === "number") {
      return (Number.isFinite(raw) && raw >= 1) ? Math.min(999999, Math.floor(raw)) : 1;
    }
    const s = String(raw).trim();
    if (!s) return 1;
    const lineM = s.match(/^Stack Size:\s*([\d,]+)/im);
    const m = lineM || s.match(/^([\d,]+)/);
    if (!m) return 1;
    const n = Number(m[1].replace(/,/g, ""));
    return (Number.isFinite(n) && n >= 1) ? Math.min(999999, Math.floor(n)) : 1;
  }

  const CART_SLOT_CANON_MAP = {
    "weapon 1": "Weapon 1",
    "weapon 2": "Weapon 2",
    "weapon 1 swap": "Weapon 1 Swap",
    "weapon 2 swap": "Weapon 2 Swap",
    "helmet": "Helmet",
    "body armour": "Body Armour",
    "gloves": "Gloves",
    "boots": "Boots",
    "amulet": "Amulet",
    "belt": "Belt",
    "ring 1": "Ring 1",
    "ring 2": "Ring 2",
    "ring 3": "Ring 3",
    "flask 1": "Flask 1",
    "flask 2": "Flask 2",
    "charm 1": "Charm 1",
    "charm 2": "Charm 2",
    "charm 3": "Charm 3",
    "charm 4": "Charm 4",
    "charm 5": "Charm 5",
    "charm 6": "Charm 6",
    "arm 1": "Arm 1",
    "arm 2": "Arm 2",
    "leg 1": "Leg 1",
    "leg 2": "Leg 2"
  };

  function normalizeCartSlotKey(slotName) {
    const trimmed = String(slotName || "").trim();
    if (!trimmed) return "";
    const low = normalizePobSlotKeyForMatch(trimmed);
    if (CART_SLOT_CANON_MAP[low]) return CART_SLOT_CANON_MAP[low];
    const jm = trimmed.match(/^jewel(?:\s+(\d+))?$/i);
    if (jm) return jm[1] ? `Jewel ${jm[1]}` : "Jewel";
    return trimmed;
  }

  function upsertVirtualCartItem(cart, entry, maxSlots = 12) {
    const list = Array.isArray(cart) ? cart.filter(Boolean) : [];
    if (!entry || typeof entry !== "object") return list.slice();
    const slotName = normalizeCartSlotKey(entry.slotName || entry.slot || "");
    const rawText = String(entry.rawText || entry.itemRaw || entry.raw || "").trim();
    if (!slotName || !rawText) return list.slice();
    const cap = Math.max(1, Math.min(12, Math.floor(fin(maxSlots, 12))));
    const normSlotLow = slotName.toLowerCase();
    const nextItem = {
      id: String(entry.id || `${slotName}:${rawText.slice(0, 48)}`),
      slotName,
      itemName: String(entry.itemName || entry.name || entry.displayName || slotName).trim() || slotName,
      baseName: String(entry.baseName || entry.base || "").trim(),
      rarity: String(entry.rarity || "Rare").trim(),
      rawText,
      priceDisplay: String(entry.priceDisplay || "").trim(),
      priceEx: (entry.priceEx != null && Number.isFinite(Number(entry.priceEx)) && Number(entry.priceEx) > 0) ? Number(entry.priceEx) : null,
      priceDiv: (entry.priceDiv != null && Number.isFinite(Number(entry.priceDiv)) && Number(entry.priceDiv) > 0) ? Number(entry.priceDiv) : null,
      directTradeUrl: (entry.directTradeUrl && /^https:\/\//i.test(String(entry.directTradeUrl).trim())) ? String(entry.directTradeUrl).trim() : "",
      tradeUrl: (entry.tradeUrl && /^https:\/\//i.test(String(entry.tradeUrl).trim())) ? String(entry.tradeUrl).trim() : "",
      iconUrl: String(entry.iconUrl || "").trim(),
      source: String(entry.source || "shopper").trim()
    };
    const existingIdx = list.findIndex(it => normalizeCartSlotKey(it && it.slotName).toLowerCase() === normSlotLow);
    const out = list.slice();
    if (existingIdx >= 0) {
      out[existingIdx] = nextItem;
      return out;
    }
    if (out.length >= cap) return out;
    out.push(nextItem);
    return out;
  }

  function removeVirtualCartItem(cart, slotName) {
    const list = Array.isArray(cart) ? cart.filter(Boolean) : [];
    const target = normalizeCartSlotKey(slotName).toLowerCase();
    if (!target) return list.slice();
    return list.filter(it => normalizeCartSlotKey(it && it.slotName).toLowerCase() !== target);
  }

  function summarizeVirtualCartCost(items, divRate = 300) {
    const list = Array.isArray(items) ? items.filter(Boolean) : [];
    const rate = (Number.isFinite(Number(divRate)) && Number(divRate) > 1) ? Number(divRate) : 300;
    let totalEx = 0;
    let pricedCount = 0;
    let unpricedCount = 0;
    for (const it of list) {
      const ex = Number(it.priceEx);
      const dv = Number(it.priceDiv);
      if (Number.isFinite(ex) && ex > 0) {
        totalEx += ex;
        pricedCount++;
      } else if (Number.isFinite(dv) && dv > 0) {
        totalEx += dv * rate;
        pricedCount++;
      } else {
        unpricedCount++;
      }
    }
    const roundedEx = Math.round(totalEx * 100) / 100;
    const totalDiv = Math.round((totalEx / rate) * 100) / 100;
    let display = "";
    if (pricedCount > 0) {
      if (totalDiv >= 1) {
        const divStr = totalDiv >= 10 ? String(Math.round(totalDiv)) : String(Number(totalDiv.toFixed(1)));
        display = `~${divStr} Div (${Math.round(roundedEx)} ex)`;
      } else {
        const exStr = roundedEx >= 10 ? String(Math.round(roundedEx)) : String(Number(roundedEx.toFixed(1)));
        display = `${exStr} ex`;
      }
      if (unpricedCount > 0) {
        display += ` + ${unpricedCount} unpriced`;
      }
    }
    return {
      totalEx: roundedEx,
      totalDiv,
      display,
      pricedCount,
      unpricedCount
    };
  }

  function buildUnlockWantedMod(step) {
    if (!step || typeof step !== "object") return null;
    const rawStatId = String(step.statId || "").trim();
    const isEquipSpirit = rawStatId.toLowerCase() === "equipment.spirit";
    const statId = isEquipSpirit ? "equipment.spirit" : rawStatId;
    if (!statId) return null;
    const minRaw = step.searchMin != null
      ? Number(step.searchMin)
      : (step.minSpirit != null ? Number(step.minSpirit) : Number(step.neededAmount));
    const min = (Number.isFinite(minRaw) && minRaw > 0) ? Math.ceil(minRaw) : null;
    const out = {
      statId,
      label: String(step.statLabel || step.label || step.rawTerm || (isEquipSpirit ? "Spirit" : statId)).trim(),
      min,
      max: null,
      rawTerm: String(step.rawTerm || (isEquipSpirit ? "spirit" : "")).trim()
    };
    if (isEquipSpirit) {
      out.minSpirit = min;
    }
    return out;
  }

  const api = {
    normalizePobSlotKeyForMatch,
    isSelfEquippedSlot,
    resolveFairCompareForSlot,
    isDpsWeaponSlot,
    effectiveDpsDelta,
    shouldAutoEnableFairView,
    formatFairSummary,
    isDeltaBlocked,
    buildDeltaWarnings,
    buildUnparsedModsNotice,
    isUnidentifiedCompare,
    resolveCompareVerdict,
    prettyVerdict,
    verdictColor,
    fmtSignedPct,
    fmtSignedInt,
    formatDeltaHeadlineBits,
    defaultBoundForMod,
    hasNumericBound,
    resolveEqFilterMin,
    formatRelativeAge,
    buildQuickListBoTag,
    parseStackQty,
    normalizeCartSlotKey,
    upsertVirtualCartItem,
    removeVirtualCartItem,
    summarizeVirtualCartCost,
    buildUnlockWantedMod
  };

  if (typeof window !== "undefined") {
    window.OmenModules = window.OmenModules || {};
    window.OmenModules.compareShared = api;
  }
  if (typeof module !== "undefined" && module.exports) {
    module.exports = api;
  }
})();
