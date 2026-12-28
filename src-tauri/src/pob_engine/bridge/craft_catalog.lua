-- Omen v9.0 - Embedded PoB2 Lua Bridge: Craft Studio Base Catalog, Mod Pool & Item Parser
-- Strict LuaJIT stackslot discipline (<80/200 locals); heavy craft emulation, DP, Monte Carlo,
-- and Recombinator math execute natively in Rust (`src-tauri/src/craft_sim/`).
local B = ... or (ARC_BRIDGE and ARC_BRIDGE._internal) or {}

local opt_str = B.opt_str
local safe_num = B.safe_num
local safe_u32 = B.safe_u32
local safe_max_hit = B.safe_max_hit
local round_n = B.round_n
local extract_output_metrics = B.extract_output_metrics
local refresh_warm_calculators = B.refresh_warm_calculators
local run_calc_with_env = B.run_calc_with_env

local ONE_HAND_TYPES = {
    ["One Hand Sword"] = true, ["One Hand Axe"] = true, ["One Hand Mace"] = true,
    ["Claw"] = true, ["Dagger"] = true, ["Spear"] = true, ["Flail"] = true,
    ["Wand"] = true, ["Sceptre"] = true,
}

local TWO_HAND_TYPES = {
    ["Two Hand Sword"] = true, ["Two Hand Axe"] = true, ["Two Hand Mace"] = true,
    ["Bow"] = true, ["Crossbow"] = true, ["Staff"] = true, ["Quarterstaff"] = true,
    ["Talisman"] = true, ["Trap"] = true,
}

local OFFHAND_TYPES = {
    ["Shield"] = true, ["Tower Shield"] = true, ["Crest Shield"] = true,
    ["Targe"] = true, ["Buckler"] = true, ["Focus"] = true, ["Quiver"] = true,
}

local JEWELLERY_TYPES = {
    ["Ring"] = true, ["Amulet"] = true, ["Belt"] = true,
}

local SPECIAL_ALLOW_BASES = {
    ["Breach Ring"] = true,
    ["Dusk Ring"] = true,
    ["Gloam Ring"] = true,
    ["Penumbra Ring"] = true,
    ["Tenebrous Ring"] = true,
    ["Unset Ring"] = true,
    ["Grasping Mail"] = true,
    ["Distorted Amulet"] = true,
}

local function classify_base_group(itemType)
    if ONE_HAND_TYPES[itemType] then return "One-Handed Weapon" end
    if TWO_HAND_TYPES[itemType] then return "Two-Handed Weapon" end
    if itemType == "Body Armour" then return "Body Armour" end
    if itemType == "Helmet" then return "Helmet" end
    if itemType == "Gloves" then return "Gloves" end
    if itemType == "Boots" then return "Boots" end
    if OFFHAND_TYPES[itemType] then return "Offhand" end
    if JEWELLERY_TYPES[itemType] then return "Jewellery" end
    if itemType == "Jewel" then return "Jewel" end
    if itemType == "Flask" then return "Flask" end
    if itemType == "Charm" then return "Charm" end
    return nil
end

local function base_essence_key(base)
    local fakeItem = { type = base.type, base = base }
    return B.resolve_essence_item_key(fakeItem) or base.type or ""
end

local function extract_base_tags_list(tagsTbl)
    local out = {}
    if type(tagsTbl) ~= "table" then return out end
    for k, v in pairs(tagsTbl) do
        if v and type(k) == "string" and k ~= "default" and not k:match("^genesis_tree_") then
            out[#out + 1] = k
        end
    end
    table.sort(out)
    return out
end

local function split_lines_str(s)
    local out = {}
    if type(s) ~= "string" or s == "" then return out end
    for ln in s:gmatch("[^\r\n]+") do
        local t = ln:gsub("^%s+", ""):gsub("%s+$", "")
        if t ~= "" then out[#out + 1] = t end
    end
    return out
end

local function extract_mod_lines(modData)
    local out = {}
    if type(modData) ~= "table" then return out end
    for i = 1, #modData do
        if type(modData[i]) == "string" and modData[i] ~= "" then
            out[#out + 1] = modData[i]
        end
    end
    return out
end

local function extract_granted_tags(modData)
    local out = {}
    if type(modData) == "table" and type(modData.tags) == "table" then
        for _, gt in ipairs(modData.tags) do
            if type(gt) == "string" and gt ~= "" then
                out[#out + 1] = gt
            end
        end
    end
    return out
end

local function extract_first_trade_hash(modData)
    if type(modData) ~= "table" or type(modData.tradeHashes) ~= "table" then return nil end
    local best = nil
    for h in pairs(modData.tradeHashes) do
        local n = tonumber(h)
        if n and (not best or n < best) then best = n end
    end
    return best
end

local function get_pob_build()
    return __mainObject__ and __mainObject__.main and __mainObject__.main.modes and __mainObject__.main.modes["BUILD"]
end

function ARC_BRIDGE.get_craft_base_catalog()
    local b = get_pob_build()
    if not b or not b.data or not b.data.itemBases then
        return { ok = false, error = "PoB2 build data not initialized" }
    end

    local weightsOverlay = B.load_craft_weights_overlay(false)
    local basesOut = {}
    local seenNames = {}

    for baseId, base in pairs(b.data.itemBases) do
        if type(base) == "table" and type(base.name) == "string" and base.name ~= "" then
            local grp = classify_base_group(base.type or "")
            local tags = base.tags or {}
            local isBlocked = (tags.demigods == true)
                or (tags.not_for_sale == true and not SPECIAL_ALLOW_BASES[base.name])
                or (base.hidden == true)
                or (base.type == "Fishing Rod")
                or (base.name:find("Runemastered", 1, true) ~= nil)
            if grp and not isBlocked and not seenNames[base.name] then
                seenNames[base.name] = true
                local req = base.req or {}
                local arm = base.armour or {}
                local wep = base.weapon or {}
                local maxQ = safe_u32(base.quality)
                if maxQ == 0 and (grp == "Jewellery") then maxQ = (base.name == "Breach Ring") and 50 or 20 end
                basesOut[#basesOut + 1] = {
                    baseId = tostring(baseId),
                    name = base.name,
                    itemType = base.type or "",
                    subType = base.subType or "",
                    group = grp,
                    essenceKey = base_essence_key(base),
                    reqLevel = safe_u32(req.level),
                    reqStr = safe_u32(req.str),
                    reqDex = safe_u32(req.dex),
                    reqInt = safe_u32(req.int),
                    socketLimit = safe_u32(base.socketLimit),
                    maxQuality = maxQ,
                    implicit = base.implicit or "",
                    tags = extract_base_tags_list(tags),
                    armour = safe_u32(arm.Armour or arm.ArmourBaseMin),
                    evasion = safe_u32(arm.Evasion or arm.EvasionBaseMin),
                    energyShield = safe_u32(arm.EnergyShield or arm.EnergyShieldBaseMin),
                    ward = safe_u32(arm.Ward or arm.WardBaseMin),
                    block = safe_u32(arm.BlockChance),
                    physMin = safe_num(wep.PhysicalMin, 0),
                    physMax = safe_num(wep.PhysicalMax, 0),
                    critChance = safe_num(wep.CritChanceBase, 0),
                    attackRate = safe_num(wep.AttackRateBase, 0),
                    reloadTime = safe_num(wep.ReloadTimeBase, 0),
                    spirit = safe_u32(base.spirit),
                    charmLimit = safe_u32(base.charm and base.charm.limit or base.charmLimit),
                }
            end
        end
    end

    table.sort(basesOut, function(a, c)
        if a.group ~= c.group then return a.group < c.group end
        if a.itemType ~= c.itemType then return a.itemType < c.itemType end
        if a.reqLevel ~= c.reqLevel then return a.reqLevel < c.reqLevel end
        return a.name < c.name
    end)

    local essencesOut = {}
    for _, ess in pairs(b.data.essences or {}) do
        if type(ess) == "table" and type(ess.name) == "string" and ess.name ~= "" then
            local nm = ess.name
            local tier = "Normal"
            local isCorr = false
            if nm:find("^Lesser ") then tier = "Lesser"
            elseif nm:find("^Greater ") then tier = "Greater"
            elseif nm:find("^Perfect ") then tier = "Perfect"
            elseif ess.tierLevel == 1 then tier = "Corrupted"; isCorr = true end
            local slotMods = {}
            local hasSlots = false
            for sk, mid in pairs(ess.mods or {}) do
                if type(sk) == "string" and type(mid) == "string" and mid ~= "" then
                    slotMods[sk] = mid
                    hasSlots = true
                end
            end
            essencesOut[#essencesOut + 1] = {
                name = nm,
                tier = tier,
                essenceType = ess.type or "",
                tierLevel = safe_u32(ess.tierLevel),
                isCorrupted = isCorr,
                spawnsFractured = (nm == "Essence of the Breach"),
                modsBySlot = hasSlots and slotMods or nil,
            }
        end
    end
    table.sort(essencesOut, function(a, c)
        if a.tierLevel ~= c.tierLevel then return a.tierLevel < c.tierLevel end
        return a.name < c.name
    end)

    return {
        ok = true,
        gamePatch = (weightsOverlay and weightsOverlay.gamePatch) or "1.0.1.1",
        weightSource = (weightsOverlay and weightsOverlay.source) or "pob2-eligibility-pool",
        weightCount = (weightsOverlay and weightsOverlay.count) or 0,
        overrideCount = (weightsOverlay and weightsOverlay.overrideCount) or 0,
        bases = basesOut,
        essences = essencesOut,
    }
end

local function serialize_studio_group(grp, totalW)
    local tiersOut = {}
    for _, t in ipairs(grp.tiers or {}) do
        local md = t._modData
        local lines = extract_mod_lines(md)
        local ranges = B.extract_mod_ranges(md)
        local rangesOut = {}
        for _, r in ipairs(ranges) do
            rangesOut[#rangesOut + 1] = { lo = r.lo, hi = r.hi }
        end
        tiersOut[#tiersOut + 1] = {
            modId = t.modId,
            affix = t.affix or "",
            text = t.text or "",
            lines = lines,
            ranges = rangesOut,
            level = safe_u32(t.level),
            tierRank = safe_u32(t.tierRank),
            totalTiers = safe_u32(t.totalTiers),
            weight = round_n(safe_num(t.weight, 1.0), 2),
            weightEstimated = (t.weightEstimated == true),
            oddsPct = (totalW > 0) and round_n((safe_num(t.weight, 0) / totalW) * 100.0, 3) or 0,
            deltaDpsPct = round_n(safe_num(t.deltaDpsPct, 0), 2),
            deltaEhpPct = round_n(safe_num(t.deltaEhpPct, 0), 2),
            deltaScore = round_n(safe_num(t.deltaScore, 0), 2),
            modTags = t.modTags or {},
            grantedTags = extract_granted_tags(md),
            tradeHash = extract_first_trade_hash(md),
        }
    end
    return {
        group = grp.group or "",
        kind = grp.kind or "Prefix",
        pool = grp.pool or "normal",
        label = grp.label or grp.group or "",
        topModId = grp.topModId or "",
        topText = grp.topText or "",
        topLevel = safe_u32(grp.topLevel),
        totalBaseTiers = safe_u32(grp.totalBaseTiers),
        eligibleTierCount = #tiersOut,
        groupWeight = round_n(safe_num(grp.groupWeight, 0), 2),
        oddsPct = (totalW > 0) and round_n((safe_num(grp.groupWeight, 0) / totalW) * 100.0, 3) or 0,
        maxDeltaDpsPct = round_n(safe_num(grp.maxDeltaDpsPct, 0), 2),
        maxDeltaEhpPct = round_n(safe_num(grp.maxDeltaEhpPct, 0), 2),
        maxDeltaScore = round_n(safe_num(grp.maxDeltaScore, 0), 2),
        modTags = grp.modTags or {},
        lordTag = grp.lordTag,
        bloodvial = grp.bloodvial,
        tiers = tiersOut,
    }
end

local function collect_studio_essence_mods(b, item, essKey)
    local out = {}
    if not essKey or essKey == "" or not b.data or not b.data.essences then return out end
    local itemMods = b.data.itemMods or {}
    for _, ess in pairs(b.data.essences) do
        local modId = type(ess) == "table" and ess.mods and ess.mods[essKey] or nil
        if type(modId) == "string" and modId ~= "" then
            local md = (itemMods.Item and itemMods.Item[modId])
                or (itemMods.Exclusive and itemMods.Exclusive[modId])
                or (itemMods.Jewel and itemMods.Jewel[modId])
            if type(md) == "table" then
                local expanded = B.expand_essence_placeholder(modId, md, item)
                local lines = (expanded and expanded[1]) or extract_mod_lines(md)
                local fakeMod = expanded and expanded[1] or md
                local ranges = B.extract_mod_ranges(fakeMod)
                local rangesOut = {}
                for _, r in ipairs(ranges) do rangesOut[#rangesOut + 1] = { lo = r.lo, hi = r.hi } end
                local kind = md.type
                if kind ~= "Prefix" and kind ~= "Suffix" then kind = "Prefix" end
                out[#out + 1] = {
                    essenceName = ess.name or "",
                    essenceType = ess.type or "",
                    tierLevel = safe_u32(ess.tierLevel),
                    isCorrupted = (ess.tierLevel == 1),
                    spawnsFractured = (ess.name == "Essence of the Breach"),
                    modId = modId,
                    kind = kind,
                    affix = md.affix or "",
                    group = opt_str(md.group) or modId,
                    level = safe_u32(md.level),
                    lines = lines,
                    text = table.concat(lines, " / "),
                    ranges = rangesOut,
                    modTags = md.modTags or {},
                    grantedTags = extract_granted_tags(md),
                }
            end
        end
    end
    table.sort(out, function(a, c)
        if a.tierLevel ~= c.tierLevel then return a.tierLevel < c.tierLevel end
        return a.essenceName < c.essenceName
    end)
    return out
end

function ARC_BRIDGE.get_craft_mod_pool(req)
    local t0 = GetTime()
    local b = get_pob_build()
    if not b or not b.data then
        return { ok = false, error = "PoB2 build data not initialized" }
    end
    req = type(req) == "table" and req or {}
    local baseName = opt_str(req.baseName)
    if not baseName or baseName == "" then
        return { ok = false, error = "Missing baseName" }
    end
    local ilvl = math.max(1, math.min(100, safe_u32(req.itemLevel)))
    if ilvl == 0 then ilvl = 82 end
    local includePobImpact = (req.includePobImpact ~= false)

    local synthRaw = string.format("Rarity: Normal\n%s\nItem Level: %d\n", baseName, ilvl)
    local okParse, item = pcall(function() return new("Item"):Item(synthRaw) end)
    if not okParse or not item or not item.base then
        return { ok = false, error = "Unknown PoE 2 base item: " .. baseName }
    end

    local effectiveTags = {}
    for k, v in pairs(item.base.tags or {}) do
        if v and type(k) == "string" and not k:match("^genesis_tree_") then
            effectiveTags[k] = true
        end
    end

    local weightsOverlay = B.load_craft_weights_overlay(false)
    local primaryTblName = B.primary_affix_table_name(item)
    local primaryTbl = b.data.itemMods and b.data.itemMods[primaryTblName] or nil
    local baseType = item.base.type or item.type or ""
    local maxP, maxS = B.compute_dynamic_affix_limits(item, baseType, "RARE")
    local preservedBone, ancientBone, gnawedBone = B.select_bone_names(item)
    local essKey = B.resolve_essence_item_key(item) or baseType

    local normalGroups = B.collect_pool_groups(item, primaryTbl, "normal", effectiveTags, {}, ilvl, nil, {}, nil)
    local desecratedGroups = {}
    if b.data.itemMods and b.data.itemMods.Desecrated then
        desecratedGroups = B.collect_pool_groups(item, b.data.itemMods.Desecrated, "desecrated", effectiveTags, {}, ilvl, nil, {}, nil)
    end
    local bloodmarkedGroups = {}
    if b.data.itemMods and b.data.itemMods.Bloodmarked then
        bloodmarkedGroups = B.collect_pool_groups(item, b.data.itemMods.Bloodmarked, "bloodmarked", effectiveTags, {}, ilvl, nil, {}, nil)
    end
    local corruptedGroups = {}
    if b.data.itemMods and b.data.itemMods.Corruption then
        corruptedGroups = B.collect_pool_groups(item, b.data.itemMods.Corruption, "corrupted", effectiveTags, {}, 999, nil, {}, nil)
    end

    local normalWeightMode = B.apply_pool_weights(normalGroups, weightsOverlay, effectiveTags)
    local desWeightMode = B.apply_pool_weights(desecratedGroups, weightsOverlay, effectiveTags)
    if normalWeightMode == "weighted" and desWeightMode ~= "weighted" and type(B.rescale_desecrated_weights_to_normal) == "function" then
        B.rescale_desecrated_weights_to_normal(desecratedGroups, normalGroups)
    end
    B.apply_pool_weights(bloodmarkedGroups, weightsOverlay, effectiveTags)
    B.apply_pool_weights(corruptedGroups, weightsOverlay, effectiveTags)

    -- Optional fast warm PoB2 impact scoring per mod group (<135ms budget)
    local slotName, useSyntheticJewel = B.resolve_craft_slot(b, item, req.slotName)
    local pobScored = false
    if includePobImpact and (slotName or useSyntheticJewel) then
        if not ARC_BRIDGE.state.calcFunc then refresh_warm_calculators(b) end
        if ARC_BRIDGE.state.calcFunc then
            local okSim, simItem = pcall(function() return new("Item"):Item(synthRaw) end)
            if okSim and simItem and simItem.base then
                local origState = {
                    spiritValue = simItem.spiritValue, charmLimit = simItem.charmLimit,
                    quality = simItem.quality, craftedQuality = simItem.craftedQuality,
                }
                local baseOut, baseEnv
                if useSyntheticJewel then
                    local node = { id = 9999999, type = "Normal", allocMode = 0, modList = simItem.modList or {} }
                    baseOut, baseEnv = run_calc_with_env(b, { addNodes = { [node] = true } }, false, false)
                else
                    baseOut, baseEnv = run_calc_with_env(b, { repSlotName = slotName, repItem = simItem }, false, false)
                end
                local baseM = extract_output_metrics(baseOut or {}, baseEnv)
                local baseDps = B.resolve_raw_primary_dps(baseOut, baseM)
                local baseEhp = safe_max_hit((baseOut and baseOut.TotalEHP) or baseM.totalEhp)
                local baseDefM = B.extract_light_def_metrics(baseOut or {}, false)
                local evaluator = B.make_craft_evaluator(b, simItem, slotName, useSyntheticJewel, baseDps, baseEhp, origState, baseOut, baseDefM)
                local tClock = os.clock()
                local budget = 0.135
                for _, grp in ipairs(normalGroups) do
                    if (os.clock() - tClock) < budget then
                        B.evaluate_group_tiers(grp, evaluator, baseM, tClock, budget)
                    end
                end
                for _, grp in ipairs(desecratedGroups) do
                    if (os.clock() - tClock) < (budget + 0.03) then
                        B.evaluate_group_tiers(grp, evaluator, baseM, tClock, budget + 0.03)
                    end
                end
                pobScored = true
            end
        end
    end

    local totalNormW, totalPrefixW, totalSuffixW = 0.0, 0.0, 0.0
    for _, grp in ipairs(normalGroups) do
        local gw = safe_num(grp.groupWeight, 0)
        totalNormW = totalNormW + gw
        if grp.kind == "Prefix" then totalPrefixW = totalPrefixW + gw
        elseif grp.kind == "Suffix" then totalSuffixW = totalSuffixW + gw end
    end
    local totalDesW = 0.0
    for _, grp in ipairs(desecratedGroups) do totalDesW = totalDesW + safe_num(grp.groupWeight, 0) end
    local totalBmW = 0.0
    for _, grp in ipairs(bloodmarkedGroups) do totalBmW = totalBmW + safe_num(grp.groupWeight, 0) end
    local totalCorW = 0.0
    for _, grp in ipairs(corruptedGroups) do totalCorW = totalCorW + safe_num(grp.groupWeight, 0) end

    local groupsOut = {}
    for _, grp in ipairs(normalGroups) do groupsOut[#groupsOut + 1] = serialize_studio_group(grp, totalNormW) end
    for _, grp in ipairs(desecratedGroups) do groupsOut[#groupsOut + 1] = serialize_studio_group(grp, totalDesW) end
    for _, grp in ipairs(bloodmarkedGroups) do groupsOut[#groupsOut + 1] = serialize_studio_group(grp, totalBmW) end
    for _, grp in ipairs(corruptedGroups) do groupsOut[#groupsOut + 1] = serialize_studio_group(grp, totalCorW) end

    local augmentsOut = {}
    if type(B.list_applicable_runes) == "function" then
        local okR, runesList = pcall(B.list_applicable_runes, b, item, 100, false, true)
        if okR and type(runesList) == "table" then
            for _, r in ipairs(runesList) do
                augmentsOut[#augmentsOut + 1] = {
                    name = r.name or "",
                    augmentType = r.augmentType or "Rune",
                    levelReq = safe_u32(r.levelReq),
                    modSummary = r.modSummary or "",
                    limit = safe_u32(r.limit),
                }
            end
        end
    end

    return {
        ok = true,
        baseName = item.baseName or baseName,
        itemType = baseType,
        subType = item.base.subType or "",
        essenceKey = essKey,
        itemLevel = ilvl,
        maxPrefixes = maxP,
        maxSuffixes = maxS,
        socketLimit = safe_u32(item.base.socketLimit),
        baseTags = extract_base_tags_list(item.base.tags),
        preservedBone = preservedBone,
        ancientBone = ancientBone,
        gnawedBone = gnawedBone,
        weightMode = (weightsOverlay and weightsOverlay.count > 0) and "weighted" or "estimated_pool",
        weightSource = (weightsOverlay and weightsOverlay.source) or "pob2-eligibility-pool",
        totalPrefixWeight = round_n(totalPrefixW, 2),
        totalSuffixWeight = round_n(totalSuffixW, 2),
        pobScored = pobScored,
        slotName = slotName,
        groups = groupsOut,
        essences = collect_studio_essence_mods(b, item, essKey),
        augments = augmentsOut,
        elapsedMs = safe_u32(GetTime() - t0),
    }
end

function ARC_BRIDGE.parse_craft_item(req)
    local b = get_pob_build()
    if not b or not b.data then
        return { ok = false, error = "PoB2 build data not initialized" }
    end
    req = type(req) == "table" and req or {}
    local rawText = opt_str(req.rawText)
    if not rawText or rawText == "" then
        return { ok = false, error = "Empty item text" }
    end
    local okParse, item = pcall(function() return new("Item"):Item(rawText) end)
    if not okParse or not item or not item.base then
        return { ok = false, error = "Unable to parse PoE 2 item text" }
    end

    local ilvl = safe_u32(item.itemLevel)
    local effectiveIlvl = (ilvl > 0) and ilvl or 82
    local rarity = (item.rarity or "NORMAL"):upper()
    local baseType = item.base.type or item.type or ""
    -- Always store true Rare affix limits (with any +/-Prefix / +/-Suffix base/mod deltas)
    -- so imported Magic items unlock full Rare caps (3P/3S, Dusk 4P/2S, Penumbra 5P/1S, etc.) on Regal.
    local maxP, maxS = B.compute_dynamic_affix_limits(item, baseType, "RARE")
    local existingMods, unrevP, unrevS, inferred = B.resolve_existing_affixes(b, item, rawText, effectiveIlvl)
    local catType, catQual = B.detect_catalyst_quality(rawText)

    local implicitsOut = {}
    for _, ml in ipairs(item.implicitModLines or {}) do
        if type(ml) == "table" and type(ml.line) == "string" and ml.line ~= "" then
            implicitsOut[#implicitsOut + 1] = ml.line
        end
    end
    local enchantsOut = {}
    for _, ml in ipairs(item.enchantModLines or {}) do
        if type(ml) == "table" and type(ml.line) == "string" and ml.line ~= "" then
            enchantsOut[#enchantsOut + 1] = ml.line
        end
    end
    local runesOut = {}
    for _, rn in ipairs(item.runes or {}) do
        if type(rn) == "string" and rn ~= "" and rn ~= "None" then
            runesOut[#runesOut + 1] = rn
        end
    end

    local affixesOut = {}
    for _, em in ipairs(existingMods or {}) do
        local lines = split_lines_str((em.text or ""):gsub(" / ", "\n"))
        local nums = {}
        for _, ln in ipairs(lines) do
            for _, n in ipairs(B.extract_line_numbers(ln)) do
                nums[#nums + 1] = n
            end
        end
        affixesOut[#affixesOut + 1] = {
            modId = em.modId or "",
            kind = em.kind or "Prefix",
            affix = em.affix or "",
            group = em.group or "",
            level = safe_u32(em.level),
            tier = em.tier,
            sourceTable = em.sourceTable or "Item",
            text = em.text or "",
            lines = lines,
            rolledValues = nums,
            fractured = (em.fractured == true),
            desecrated = (em.desecrated == true),
            bloodmarked = (em.bloodmarked == true),
            inferred = (em.inferred == true),
            modTags = em.modTags or {},
            grantedTags = em.grantedTags or {},
        }
    end

    local socketsCount = safe_u32(item.itemSocketCount)
    if socketsCount == 0 and #runesOut > 0 then socketsCount = #runesOut end

    return {
        ok = true,
        name = item.title or item.name or item.baseName or "",
        baseName = item.baseName or "",
        itemType = baseType,
        subType = item.base.subType or "",
        rarity = rarity,
        itemLevel = effectiveIlvl,
        quality = safe_u32(item.quality),
        catalystType = catType,
        catalystQuality = safe_u32(catQual),
        sockets = socketsCount,
        socketedRunes = runesOut,
        corrupted = (item.corrupted == true),
        doubleCorrupted = (item.doubleCorrupted == true),
        sanctified = (item.sanctified == true),
        mirrored = (item.mirrored == true),
        desecrated = (item.desecrated == true) or ((unrevP + unrevS) > 0),
        unrevealedPrefixes = unrevP,
        unrevealedSuffixes = unrevS,
        inferredAffixes = (inferred == true),
        maxPrefixes = maxP,
        maxSuffixes = maxS,
        implicits = implicitsOut,
        enchants = enchantsOut,
        affixes = affixesOut,
    }
end
