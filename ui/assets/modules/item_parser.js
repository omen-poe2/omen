/* ==========================================================================
   Omen — PoE 2 Clipboard & XML Gear Parser
   ========================================================================== */
(() => {
  "use strict";
  window.OmenModules = window.OmenModules || {};

  window.OmenModules.createItemParser = function createItemParser(ctx) {
    function detectGearSlot(itemClass, baseOrName = "") {
      const ic = (itemClass || "").toLowerCase();
      const bn = (baseOrName || "").toLowerCase();
      if (/shield|buckler|targe|focus|foci|quiver/.test(ic)) return "Weapon2";
      if (/sceptre/.test(ic)) return "OneHandWeapon";
      if (/crossbow|bow|two hand|quarterstaff|warstaff|staff|staves|talisman|\btraps?\b|fishing rod/.test(ic)) return "Weapon";
      if (/one hand|wand|dagger|claw|spear|flail/.test(ic)) return "OneHandWeapon";
      if (/helmet/.test(ic)) return "Helm";
      if (/body armour/.test(ic)) return "BodyArmour";
      if (/glove/.test(ic)) return "Gloves";
      if (/boot/.test(ic)) return "Boots";
      if (/amulet/.test(ic)) return "Amulet";
      if (/ring/.test(ic)) return "Ring";
      if (/belt/.test(ic)) return "Belt";
      if (/life flask/.test(ic)) return "Flask1";
      if (/mana flask/.test(ic)) return "Flask2";
      if (/flask/.test(ic)) return "Flask";
      if (/charm/.test(ic)) return "Charm";
      if (/jewel/.test(ic)) return "Jewel";
      if (/transcendent\s*leg/.test(ic) || (/transcendent\s*limb/.test(ic) && /\blegs?\b/.test(bn))) return "Leg 1";
      if (/transcendent\s*arm|transcendent\s*limb/.test(ic)) return "Arm 1";
      if (/prospero'?s?\s*coin|assassin\s*coin/.test(ic) || /prospero'?s?\s*coin/.test(bn)) return "Prospero's Coin 1";
      return null;
    }

    function inferItemClassFromHintAndBase(hintSlot, base, raw) {
      const b = String(base || "").toLowerCase().trim();
      const s = String(hintSlot || "");
      if (/crossbow/i.test(b)) return "Crossbows";
      if (/talisman/i.test(b)) return "Talismans";
      if (/\btrap\b/i.test(b)) return "Traps";
      if (/fishing rod/i.test(b)) return "Fishing Rods";
      if (/sceptre/i.test(b)) return "Sceptres";
      if (/wand/i.test(b)) return "Wands";
      if (/quarterstaff|warstaff/i.test(b)) return "Quarterstaves";
      if (/\bstaff\b/i.test(b)) return "Staves";
      if (/\bbow\b/i.test(b)) return "Bows";
      if (/spear/i.test(b)) return "Spears";
      if (/flail/i.test(b)) return "Flails";
      if (/greataxe|halberd|glaive|bardiche|poleaxe/i.test(b)) return "Two Hand Axes";
      if (/\baxe\b|hatchet|cleaver/i.test(b)) return "One Hand Axes";
      if (/greatsword|longsword|claymore|zweihander|bastard sword/i.test(b)) return "Two Hand Swords";
      if (/sword|scimitar|cutlass|falchion|sabre|kopis|\bblade\b/i.test(b)) return "One Hand Swords";
      if (/maul|greathammer|greatclub|sledgehammer|warhammer/i.test(b)) return "Two Hand Maces";
      if (/mace|\bclub\b|hammer|warpick|morning star/i.test(b)) return "One Hand Maces";
      if (/dagger|shank|knife|\bkris\b|\bdirk\b|cinquedea/i.test(b)) return "Daggers";
      if (/\bclaw\b/i.test(b)) return "Claws";
      if (/quiver/i.test(b)) return "Quivers";
      if (/focus|tome/i.test(b)) return "Foci";
      if (/buckler/i.test(b)) return "Bucklers";
      if (/shield|targe/i.test(b)) return "Shields";
      if (/transcendent.*leg|\b(?:evasive|sprinters?|sturdy|surefooted|calm|restorative)\s+leg\b/i.test(b) || /^Leg\s*[12]?$/i.test(s)) return "Transcendent Legs";
      if (/transcendent.*arm|\b(?:guarding|combat|caster|decrepifying|deflective|commanding)\s+arm\b/i.test(b) || /^Arm\s*[12]?$/i.test(s)) return "Transcendent Arms";
      if (/transcendent\s+limb/i.test(b)) return /\bleg\b/i.test(b) ? "Transcendent Legs" : "Transcendent Arms";
      if (/prospero'?s?\s+coin|assassin\s+coin/i.test(b) || /^Prospero'?s?\s+Coin/i.test(s)) return "Prospero's Coins";
      if (/charm/i.test(b) || /^Charm/i.test(s)) return "Charms";
      if (/life flask/i.test(b)) return "Life Flasks";
      if (/mana flask/i.test(b)) return "Mana Flasks";
      if (/flask/i.test(b) || /^Flask/i.test(s)) return "Flasks";
      if (/\bjewel\b|^(?:time-lost\s+)?(?:diamond|emerald|ruby|sapphire)$/i.test(b) || (/jewel|diamond|emerald|ruby|sapphire/i.test(b) && /^Jewel/i.test(s))) return "Jewels";
      if (s === "Helm" || s === "Helmet") return "Helmets";
      if (s === "BodyArmour" || s === "Body Armour") return "Body Armours";
      if (s === "Gloves") return "Gloves";
      if (s === "Boots") return "Boots";
      if (s === "Amulet") return "Amulets";
      if (/^Ring/i.test(s)) return "Rings";
      if (s === "Belt") return "Belts";
      if (s === "Weapon" || s === "Weapon 1" || s === "Weapon2" || s === "Weapon 2") {
        if (/^Spirit:\s*\d+/im.test(raw || "")) return "Sceptres";
        return "Weapons";
      }
      return "Equipment";
    }

    function decodeXmlEntities(str) {
      return String(str || "")
        .replace(/&apos;/g, "'")
        .replace(/&quot;/g, '"')
        .replace(/&amp;/g, "&")
        .replace(/&lt;/g, "<")
        .replace(/&gt;/g, ">");
    }

    function stripPobXmlTags(line) {
      return decodeXmlEntities(line)
        .replace(/^(?:\{[^}]+\}\s*)+/g, "")
        // Strip Ctrl+Alt+C attached rolled ranges and single-value base tags (e.g. "+72(60-79)" -> "+72", "+1(1)" -> "+1", "30(25-35)%" -> "30%")
        .replace(/(?<=\d)\(\s*-?\d+(?:\.\d+)?(?:\s*-\s*-?\d+(?:\.\d+)?)?\s*\)/g, "")
        // Only average standalone unrolled (min-max) ranges NOT preceded by a digit (e.g. PoB2 template ranges)
        .replace(/(?<!\d)\(\s*(-?\d+(?:\.\d+)?)\s*-\s*(-?\d+(?:\.\d+)?)\s*\)/g, (_, a, b) => String(Math.round((Number(a) + Number(b)) / 2)))
        .trim();
    }

    function parsePoE2Item(rawInput, hintSlot = null) {
      if (!rawInput || typeof rawInput !== "string") return null;
      // Strip PoE 2's unusable-item banner from raw itself so stored/forwarded raw text stays clean!
      const raw = rawInput.replace(/^[ \t]*You cannot use this item\.?\s*(?:Its stats will be ignored\.?)?[ \t]*(?:\r?\n)?/gim, "");
      const decodedRaw = decodeXmlEntities(raw);
      const hasItemClass = decodedRaw.includes("Item Class:");
      const hasRarity = /^\s*Rarity:\s*\w+/im.test(decodedRaw);
      if (!hasItemClass && !hasRarity) return null;
      const lines = decodedRaw
        .split(/\r?\n/)
        .map(l => l.trim())
        .filter(Boolean);
      const rarityLine = lines.find(l => /^Rarity:/i.test(l)) || "";
      const rarityRaw = rarityLine.replace(/^Rarity:/i, "").trim() || "Normal";
      const rarity = rarityRaw.charAt(0).toUpperCase() + rarityRaw.slice(1).toLowerCase();
      const rIdx = lines.indexOf(rarityLine);
      let nameIdx = rIdx >= 0 ? rIdx + 1 : 0;
      while (nameIdx < lines.length && lines[nameIdx].startsWith("----")) nameIdx++;
      const isUnidentifiedRaw = /^Unidentified$/im.test(decodedRaw);
      const name = (lines[nameIdx] && !lines[nameIdx].includes(":")) ? lines[nameIdx] : "";
      const baseCand = lines[nameIdx + 1] || "";
      const isStatusOrModLine = (ln) => /^(?:Corrupted|Twice Corrupted|Sanctified|Mirrored|Unidentified|Mutated|Vaal Unique)$/i.test(ln) || /^[+\-#0-9{]/.test(ln);
      const canHaveSeparateBase = !isUnidentifiedRaw && (rarity === "Rare" || rarity === "Unique" || rarity === "Relic");
      const base = (canHaveSeparateBase && baseCand && !baseCand.startsWith("----") && !baseCand.includes(":") && !isStatusOrModLine(baseCand)) ? baseCand : "";
      let itemClass = (lines.find(l => l.startsWith("Item Class:")) || "").replace("Item Class:", "").trim();
      if (!itemClass) itemClass = inferItemClassFromHintAndBase(hintSlot, base || name, decodedRaw);
      const finalName = name || itemClass;
      const displayName = base ? `${finalName} (${base})` : finalName;
      const slot = hintSlot || detectGearSlot(itemClass, `${base} ${name}`);
      const ilvlM = decodedRaw.match(/Item Level:\s*(\d+)/i);
      const ilvl = ilvlM ? Number(ilvlM[1]) : null;
      const apsM = decodedRaw.match(/Attacks per Second:\s*([\d.]+)/i);
      const aps = apsM ? parseFloat(apsM[1]) : 0;
      const reloadM = decodedRaw.match(/Reload Time:\s*([\d.]+)/i);
      const reload = reloadM ? parseFloat(reloadM[1]) : null;
      const smSock = decodedRaw.match(/^Sockets:\s*([^\r\n]+)/im);
      const socketCount = smSock ? (smSock[1].replace(/\([^)]*\)/g, "").match(/[SRGBWJ]/gi) || []).length : 0;
      const runes = [];
      for (const l of lines) {
        const rm = l.match(/^Rune:\s*(.+)$/i);
        if (rm && rm[1].trim() && rm[1].trim().toLowerCase() !== "none") runes.push(rm[1].trim());
      }
      const cleanLines = lines.map(stripPobXmlTags);
      const cleanRaw = cleanLines.join("\n");
      // Player-only lines exclude "Allies in your Presence ..." / "Minions ..." auras so Sceptre minion buffs
      // don't falsely show as player resistances/life/speed on Gear cards!
      const playerCleanRaw = cleanLines
        .filter(l => !/^(?:Allies in your Presence|Minions?\b|Your Minions?\b)/i.test(l))
        .join("\n");

      function sumRanges(line) {
        let avg = 0;
        for (const m of (line || "").matchAll(/(\d+)\s*-\s*(\d+)/g)) avg += (Number(m[1]) + Number(m[2])) / 2;
        return avg;
      }
      let physAvg = 0, eleAvg = 0, chaosAvg = 0;
      for (const l of lines) {
        if (l.startsWith("Physical Damage:")) physAvg += sumRanges(l);
        else if (l.startsWith("Elemental Damage:") || l.startsWith("Fire Damage:") || l.startsWith("Cold Damage:") || l.startsWith("Lightning Damage:")) eleAvg += sumRanges(l);
        else if (l.startsWith("Chaos Damage:")) chaosAvg += sumRanges(l);
      }
      const isWeapon = aps > 0 && (physAvg + eleAvg + chaosAvg) > 0;
      const isCrossbow = /crossbow/i.test(itemClass);
      const physDps = isWeapon ? +(physAvg * aps).toFixed(1) : 0;
      const eleDps = isWeapon ? +(eleAvg * aps).toFixed(1) : 0;
      const totalDps = +(physDps + eleDps + (isWeapon ? chaosAvg * aps : 0)).toFixed(1);

      const tags = [];
      let projLvls = 0, moveSpeed = 0, attackSpeed = 0, spirit = 0, life = 0, fireRes = 0, coldRes = 0, lightRes = 0, chaosRes = 0;
      let skillLvlTag = "";
      const skillLvlM = cleanRaw.match(/\+(\d+)(?:\([^)]*\))?\s+to Level of all ((?:(?:Projectile|Attack|Crossbow|Spell|Melee|Minion|Fire|Cold|Lightning|Chaos|Physical|Bow|Quarterstaff|Warstaff|Elemental|Totem|Curse|Trap|Shapeshift|Primal|Occult|Spear|Mace|Sword|Axe|Flail|Dagger|Claw|Companion|Warcry|Mark|Hazard|Aura|Herald)\s+){0,2})Skills/i);
      if (skillLvlM) {
        projLvls = Number(skillLvlM[1]);
        const kindLbl = skillLvlM[2] ? `${skillLvlM[2].trim()} ` : "";
        skillLvlTag = `+${projLvls} ${kindLbl}Skills`;
        tags.push(skillLvlTag);
      }
      let isRandomMoveSpeed = false;
      let randMsMax = 0;
      const randMsM = playerCleanRaw.match(/0%\s+to\s+(\d+)%\s+increased Movement Speed\s+at random/i);
      if (randMsM) {
        isRandomMoveSpeed = true;
        randMsMax = Number(randMsM[1]);
        moveSpeed = Math.round(randMsMax / 2);
        tags.push(`0–${randMsMax}% Random Move Speed (~${moveSpeed}% avg)`);
      } else {
        for (const m of playerCleanRaw.matchAll(/(\d+)(?:\([^)]*\))?%\s+increased Movement Speed/gi)) moveSpeed += Number(m[1]);
        if (moveSpeed) tags.push(`${moveSpeed}% Move Speed`);
      }
      for (const m of playerCleanRaw.matchAll(/(\d+)(?:\([^)]*\))?%\s+increased (?:Attack|Skill) Speed/gi)) attackSpeed += Number(m[1]);
      if (attackSpeed) tags.push(`${attackSpeed}% Attack Speed`);
      let castSpeed = 0, moreSpellDmg = 0, spellDmg = 0, extraEleDmg = 0, flatEs = 0, maxMana = 0;
      for (const m of playerCleanRaw.matchAll(/(\d+)(?:\([^)]*\))?%\s+increased Cast Speed/gi)) castSpeed += Number(m[1]);
      if (castSpeed) tags.push(`${castSpeed}% Cast Speed`);
      for (const m of playerCleanRaw.matchAll(/(\d+)(?:\([^)]*\))?%\s+more Spell Damage/gi)) moreSpellDmg += Number(m[1]);
      if (moreSpellDmg) tags.push(`${moreSpellDmg}% more Spell Dmg`);
      for (const m of playerCleanRaw.matchAll(/(\d+)(?:\([^)]*\))?%\s+increased (?:Spell|Cold|Fire|Lightning|Chaos|Elemental) Damage/gi)) spellDmg += Number(m[1]);
      if (spellDmg) tags.push(`+${spellDmg}% Spell/Ele Dmg`);
      for (const m of playerCleanRaw.matchAll(/Gain (\d+)(?:\([^)]*\))?%\s+of Damage as Extra (?:Cold|Fire|Lightning|Chaos)/gi)) extraEleDmg += Number(m[1]);
      if (extraEleDmg) tags.push(`+${extraEleDmg}% Extra Ele`);
      const baseSpiritM = decodedRaw.match(/^Spirit:\s*(\d+)/im);
      if (baseSpiritM) {
        spirit = Number(baseSpiritM[1]);
      } else {
        for (const m of playerCleanRaw.matchAll(/\+(\d+)(?:\([^)]*\))?\s+to\s+(?:maximum\s+)?Spirit/gi)) spirit += Number(m[1]);
      }
      if (spirit) tags.push(`+${spirit} Spirit`);
      for (const m of playerCleanRaw.matchAll(/\+(\d+)(?:\([^)]*\))?\s+to maximum Life/gi)) life += Number(m[1]);
      if (life) tags.push(`+${life} Life`);
      const baseEsM = decodedRaw.match(/^Energy Shield:\s*(\d+)/im);
      if (baseEsM) flatEs = Number(baseEsM[1]);
      else {
        for (const m of playerCleanRaw.matchAll(/\+(\d+)(?:\([^)]*\))?\s+to maximum Energy Shield/gi)) flatEs += Number(m[1]);
      }
      if (flatEs >= 20) tags.push(`${flatEs} ES`);
      const wardM = decodedRaw.match(/^(?:Runic\s+)?Ward:\s*(\d+)/im);
      const ward = wardM ? Number(wardM[1]) : 0;
      if (ward > 0) tags.push(`${ward} Ward`);
      const blockM = decodedRaw.match(/^(?:Block chance|Chance to Block):\s*([\d.]+)%/im);
      const blockChance = blockM ? parseFloat(blockM[1]) : 0;
      if (blockChance > 0) tags.push(`${blockChance}% Block`);
      const charmSlotsM = decodedRaw.match(/^Charm Slots:\s*(\d+)/im);
      const charmSlots = charmSlotsM ? Number(charmSlotsM[1]) : 0;
      if (charmSlots > 0) tags.push(`${charmSlots} Charm Slot${charmSlots > 1 ? "s" : ""}`);
      for (const m of playerCleanRaw.matchAll(/\+(\d+)(?:\([^)]*\))?\s+to maximum Mana/gi)) maxMana += Number(m[1]);
      if (maxMana >= 25) tags.push(`+${maxMana} Mana`);
      for (const m of playerCleanRaw.matchAll(/([+-]\d+)(?:\([^)]*\))?%\s+to Fire Resistance/gi)) fireRes += Number(m[1]);
      for (const m of playerCleanRaw.matchAll(/([+-]\d+)(?:\([^)]*\))?%\s+to Cold Resistance/gi)) coldRes += Number(m[1]);
      for (const m of playerCleanRaw.matchAll(/([+-]\d+)(?:\([^)]*\))?%\s+to Lightning Resistance/gi)) lightRes += Number(m[1]);
      for (const m of playerCleanRaw.matchAll(/([+-]\d+)(?:\([^)]*\))?%\s+to all Elemental Resistances/gi)) { const v = Number(m[1]); fireRes += v; coldRes += v; lightRes += v; }
      for (const m of playerCleanRaw.matchAll(/([+-]\d+)(?:\([^)]*\))?%\s+to Chaos Resistance/gi)) chaosRes += Number(m[1]);
      const addDualRes = (elem, val) => {
        const k = String(elem || "").toLowerCase();
        if (k === "fire") fireRes += val;
        else if (k === "cold") coldRes += val;
        else if (k === "lightning") lightRes += val;
        else if (k === "chaos") chaosRes += val;
      };
      for (const m of playerCleanRaw.matchAll(/([+-]\d+)(?:\([^)]*\))?%\s+to\s+(Fire|Cold|Lightning|Chaos)\s+and\s+(Fire|Cold|Lightning|Chaos)\s+Resistances?/gi)) {
        const v = Number(m[1]);
        addDualRes(m[2], v);
        addDualRes(m[3], v);
      }
      const totalEleRes = fireRes + coldRes + lightRes;
      if (fireRes || coldRes || lightRes) tags.push(`${totalEleRes >= 0 ? "+" : ""}${totalEleRes}% Ele Res (F${fireRes}/C${coldRes}/L${lightRes})`);
      if (chaosRes) tags.push(`${chaosRes >= 0 ? "+" : ""}${chaosRes}% Chaos Res`);
      if (runes.length) tags.push(`Runes: ${runes.join(", ")}`);
      for (const m of cleanRaw.matchAll(/Adds (\d+)\s+to\s+(\d+)\s+(Physical|Fire|Cold|Lightning|Chaos)\s+damage to (Attacks|Spells)/gi)) {
        if (!isWeapon || /spells/i.test(m[4])) tags.push(`+${m[1]}-${m[2]} ${m[3]} ${/spells/i.test(m[4]) ? "Spell" : "Attack"} Dmg`);
      }
      if (/leeched as mana|leech.*as mana/i.test(cleanRaw)) tags.push("Mana Leech");
      if (/gain \d+ mana per enemy killed/i.test(cleanRaw)) tags.push("Mana on Kill");

      const doubleCorrupted = /^Twice Corrupted$/im.test(cleanRaw);
      const corrupted = doubleCorrupted || /^Corrupted$/im.test(cleanRaw);
      const sanctified = /^Sanctified$/im.test(cleanRaw);
      const mirrored = /^Mirrored$/im.test(cleanRaw);
      const unidentified = /^Unidentified$/im.test(cleanRaw);
      let mutated = /^Mutated$/im.test(cleanRaw) || /^Vaal Unique$/im.test(cleanRaw);

      const isInfiniteAmmoUnique = /not\s*\r?\n?\s*expend Ammunition if you've Reloaded Recently/i.test(cleanRaw);
      if (isInfiniteAmmoUnique) tags.push("Free Ammo Burst (+25% Sustained)");
      const coopOptIn = !!(document.getElementById("ovCoopPartner") && document.getElementById("ovCoopPartner").checked);
      const coopArch = ctx.COOP_ARCHETYPES[ctx.state.coopArchetype || "minion_witch"] || ctx.COOP_ARCHETYPES.minion_witch;
      const isShadowLoot = coopOptIn && coopArch.match(itemClass, cleanRaw) && (rarity === "Rare" || rarity === "Unique" || /rattling sceptre/i.test(base + " " + name));
      if (isShadowLoot) tags.push(`Co-Op Loot (${coopArch.label.split(" ")[0]})`);

      // Parse PoE 2 Prefix / Suffix Affix Tiers ({ Prefix Modifier "Hale" (Tier: 10) — Life }\n+14(10-19) to maximum Life)
      const parsedMods = [];
      let prefixCount = 0, suffixCount = 0, topTierCount = 0;
      const rawLines = raw.split(/\r?\n/);
      for (let i = 0; i < rawLines.length; i++) {
        const ln = rawLines[i].trim();
        const unrevDes = ln.match(/^Desecrated\s+(Prefix|Suffix)$/i);
        if (unrevDes) {
          const kind = unrevDes[1].toLowerCase() === "prefix" ? "Prefix" : "Suffix";
          if (kind === "Prefix") prefixCount++;
          else suffixCount++;
          parsedMods.push({ kind, name: "Desecrated", tier: 0, text: ln, isTopTier: false, desecrated: true });
          continue;
        }
        const hdrM = ln.match(/^\{\s*(?:(Desecrated|Fractured|Crafted|Bloodmarked|Mutated|Vaal\s+Unique)\s+)?(Prefix|Suffix)\s+Modifier\s+"([^"]+)"(?:\s*\(Tier:\s*(\d+)\))?/i);
        if (!hdrM) continue;
        if (hdrM[1] && /mutated|vaal\s+unique/i.test(hdrM[1])) mutated = true;
        const kind = hdrM[2].toLowerCase() === "prefix" ? "Prefix" : "Suffix";
        const modName = hdrM[3];
        const tier = hdrM[4] ? Number(hdrM[4]) : 0;
        if (kind === "Prefix") prefixCount++;
        else suffixCount++;
        if (tier > 0 && tier <= 2) topTierCount++;
        const modStatLines = [];
        let j = i + 1;
        let inReminder = false;
        while (j < rawLines.length) {
          const nxt = rawLines[j].trim();
          if (!nxt || nxt.startsWith("{") || nxt.startsWith("----")) break;
          if (inReminder) {
            if (nxt.endsWith(")")) inReminder = false;
            j++;
            continue;
          }
          // Skip parenthesized PoE 2 reminder text lines while preserving standalone "(min-max)" template mod lines
          if (/^\((?!\s*-?\d+(?:\.\d+)?\s*-\s*-?\d+(?:\.\d+)?\s*\))/.test(nxt)) {
            if (!nxt.endsWith(")")) inReminder = true;
            j++;
            continue;
          }
          modStatLines.push(stripPobXmlTags(nxt));
          j++;
        }
        const cleanModText = modStatLines.join(" / ");
        parsedMods.push({ kind, name: modName, tier, text: cleanModText || modName, isTopTier: tier > 0 && tier <= 2, modTag: hdrM[1] || "" });
      }
      if (mutated) tags.push("Mutated");
      if (sanctified) tags.push("Sanctified");
      else if (mirrored) tags.push("Mirrored");
      else if (doubleCorrupted) tags.push("Twice Corrupted");
      else if (corrupted) tags.push("Corrupted");
      if (unidentified) tags.push("Unidentified");

      const isJewelItem = /\bjewels?\b/i.test(itemClass);
      const maxAffix = rarity === "Magic" ? 1 : (rarity === "Rare" ? (isJewelItem ? 2 : 3) : 0);
      const hasAdvancedTiers = parsedMods.length > 0;
      const openPrefixes = (hasAdvancedTiers && maxAffix) ? Math.max(0, maxAffix - prefixCount) : 0;
      const openSuffixes = (hasAdvancedTiers && maxAffix) ? Math.max(0, maxAffix - suffixCount) : 0;
      if (topTierCount > 0) tags.unshift(`${topTierCount}× T1–T2 Mod${topTierCount > 1 ? "s" : ""}`);

      return {
        raw, itemClass, rarity, name: finalName, base, displayName, slot, ilvl, isWeapon, isCrossbow, aps, reload,
        socketCount, runes, ward, blockChance, charmSlots,
        corrupted, doubleCorrupted, sanctified, mirrored, unidentified, mutated,
        physDps, eleDps, totalDps, projLvls, skillLvlTag, fireRes, coldRes, lightRes, chaosRes, totalEleRes,
        life, spirit, moveSpeed, isRandomMoveSpeed, randMsMax, attackSpeed, isInfiniteAmmoUnique, isShadowLoot, tags,
        parsedMods, hasAdvancedTiers, prefixCount, suffixCount, openPrefixes, openSuffixes, topTierCount,
        price: null, pobCompare: null, pobMatchedMods: null, pobDefaultTradeUrl: "", pobLeague: null
      };
    }

    return {
      detectGearSlot,
      inferItemClassFromHintAndBase,
      decodeXmlEntities,
      stripPobXmlTags,
      parsePoE2Item
    };
  };
})();
