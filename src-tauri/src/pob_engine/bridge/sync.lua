-- Omen v7.3 - Embedded PoB2 Lua Bridge: Character Sheet, Sync & Combat Config
local B = ... or (ARC_BRIDGE and ARC_BRIDGE._internal) or {}

local opt_str = B.opt_str
local opt_num = B.opt_num
local safe_num = B.safe_num
local safe_u32 = B.safe_u32
local normalize_slot_name = B.normalize_slot_name
local normalize_attr_name = B.normalize_attr_name
local resolve_class_ids = B.resolve_class_ids
local extract_output_metrics = B.extract_output_metrics
local refresh_warm_calculators = B.refresh_warm_calculators
local auto_detect_boss_skill_index = B.auto_detect_boss_skill_index
local round_n = B.round_n
local get_active_skill_name = B.get_active_skill_name
local serialize_gem_obj = B.serialize_gem_obj
local apply_combat_config = B.apply_combat_config
local extract_custom_mods = B.extract_custom_mods

function ARC_BRIDGE.get_character_sheet()
    local b = __mainObject__.main.modes["BUILD"]
    build = b
    local baseOut = ARC_BRIDGE.state.calcBase or b.calcsTab.mainOutput
    local mainEnv = ARC_BRIDGE.state.mainEnv or (b.calcsTab and b.calcsTab.mainEnv)
    local metrics = extract_output_metrics(baseOut, mainEnv)

    local bossDps = nil
    local bossSkillName = nil
    local bossDpsSingleFrag = nil
    local bossPulseDps = nil
    local bossProjCount = nil
    local bossDpsMerged = nil
    local bossEval = ARC_BRIDGE.state.bossBaseEval
    if bossEval and ARC_BRIDGE.state.bossSkillIndex then
        bossDps = bossEval.dps
        bossSkillName = get_active_skill_name(b, ARC_BRIDGE.state.bossSkillIndex)
        if bossEval.mergedDps ~= nil then
            bossDpsSingleFrag = bossEval.singleFragDps
            bossPulseDps = bossEval.pulseDps
            bossProjCount = bossEval.projCount
            bossDpsMerged = bossEval.mergedDps
            metrics.bossDpsSingleFrag = bossDpsSingleFrag
            metrics.bossPulseDps = bossPulseDps
            metrics.bossProjCount = bossProjCount
            metrics.bossDpsMerged = bossDpsMerged
        end
    elseif ARC_BRIDGE.state.bossCalcBase and ARC_BRIDGE.state.bossSkillIndex then
        local bm = extract_output_metrics(ARC_BRIDGE.state.bossCalcBase, false)
        bossDps = bm.combinedDps
        bossSkillName = get_active_skill_name(b, ARC_BRIDGE.state.bossSkillIndex)
    end

    local usedPassives, ascPassives, _, _, ws1Used, ws2Used, ws3Used = b.spec:CountAllocNodes()
    -- Match PoB2 Build.lua:1018-1025, 1051: subtract shared weapon set points across Sets I/II/III
    local ws1 = ws1Used or 0
    local ws2 = ws2Used or 0
    local ws3 = ws3Used or 0
    local wsShared = (ws1 + ws2 + ws3) - math.max(ws1, ws2, ws3)
    local normalPassives = math.max(0, (usedPassives or 0) - wsShared)
    local equippedSlots = {}
    local activeSlots = {}
    local slotOrder = {
        "Weapon 1", "Weapon 2",
        "Weapon 1 Swap", "Weapon 2 Swap",
        "Weapon 1 Set 3", "Weapon 2 Set 3",
        "Helmet", "Body Armour", "Gloves", "Boots",
        "Amulet", "Ring 1", "Ring 2", "Ring 3", "Belt",
        "Flask 1", "Flask 2",
        "Charm 1", "Charm 2", "Charm 3", "Charm 4", "Charm 5", "Charm 6",
        "Arm 1", "Arm 2", "Leg 1", "Leg 2",
        "Prospero's Coin 1", "Prospero's Coin 2",
    }
    local wepSetCount = 2
    if b.itemsTab and type(b.itemsTab.GetWeaponSetCount) == "function" then
        local okWsc, wsc = pcall(function() return b.itemsTab:GetWeaponSetCount() end)
        if okWsc and type(wsc) == "number" and wsc >= 1 then
            wepSetCount = wsc
        end
    end
    local function extract_runes_list(item)
        local rl = {}
        local seenIdx = {}
        if item and type(item.runes) == "table" then
            for _, rn in ipairs(item.runes) do
                if type(rn) == "string" and rn ~= "" and rn ~= "None" then
                    rl[#rl + 1] = rn
                    seenIdx[rn:lower()] = true
                end
            end
        end
        if #rl == 0 and item and type(item.raw) == "string" then
            for line in item.raw:gmatch("[^\r\n]+") do
                local rn = line:match("^%s*Rune:%s*(.+)%s*$")
                if rn and rn ~= "" and rn ~= "None" then
                    rl[#rl + 1] = rn
                end
            end
        end
        return rl
    end
    for _, sName in ipairs(slotOrder) do
        local slot = b.itemsTab.slots[sName]
        local isShown = true
        if slot and slot.weaponSet then
            if slot.weaponSet > wepSetCount then
                isShown = false
            end
        elseif slot and type(slot.shown) == "function" then
            local okS, sh = pcall(slot.shown)
            if okS and not sh then isShown = false end
        end
        if slot and not slot.inactive and isShown then
            activeSlots[#activeSlots + 1] = sName
        end
        local item = slot and slot.selItemId and b.itemsTab.items[slot.selItemId]
        if item then
            local wd = item.weaponData and item.weaponData[1]
            equippedSlots[sName] = {
                name = item.name or item.title or item.baseName or "",
                baseName = item.baseName or "",
                rarity = item.rarity or "NORMAL",
                itemLevel = safe_u32(item.itemLevel),
                type = item.type or "",
                subType = (item.base and item.base.subType) or "",
                sockets = safe_u32(item.itemSocketCount),
                runes = extract_runes_list(item),
                weaponDps = wd and round_n(wd.TotalDPS, 1) or nil,
                physDps = wd and round_n(wd.PhysicalDPS, 1) or nil,
                eleDps = wd and round_n(wd.ElementalDPS, 1) or nil,
                attackRate = wd and round_n(wd.AttackRate, 2) or nil,
                critChance = wd and round_n(wd.CritChance, 2) or nil,
            }
        end
    end
    -- Include allocated tree Jewel sockets cleanly
    local jewelNames = {}
    for sName, slot in pairs(b.itemsTab.slots or {}) do
        if type(sName) == "string" and sName:find("^Jewel ") and not slot.inactive then
            jewelNames[#jewelNames + 1] = sName
        end
    end
    table.sort(jewelNames)
    for _, jName in ipairs(jewelNames) do
        activeSlots[#activeSlots + 1] = jName
        local slot = b.itemsTab.slots[jName]
        local item = slot and slot.selItemId and b.itemsTab.items[slot.selItemId]
        if item then
            equippedSlots[jName] = {
                name = item.name or item.title or item.baseName or "",
                baseName = item.baseName or "",
                rarity = item.rarity or "NORMAL",
                itemLevel = safe_u32(item.itemLevel),
                type = item.type or "Jewel",
                subType = (item.base and item.base.subType) or "",
                sockets = 0,
                runes = {},
            }
        end
    end

    -- M1 fix: Probe all PoE 2 offhand archetypes (Shield, Quiver, Focus, Sceptre, 1H Sword) via IsItemValidForSlot
    -- so Spell Staves, InstrumentsOfPower, LordOfTheWilds, ArcaneArchery, and Giant's Blood are 100% accurate!
    local wep2Locked = false
    local w1Slot = b.itemsTab.slots["Weapon 1"]
    local w1Item = w1Slot and w1Slot.selItemId and b.itemsTab.items[w1Slot.selItemId]
    if w1Item and w1Item.base then
        local offhandProbes = {
            "Rarity: NORMAL\nSplintered Tower Shield\n",
            "Rarity: NORMAL\nBroadhead Quiver\n",
            "Rarity: NORMAL\nTwig Focus\n",
            "Rarity: NORMAL\nRattling Sceptre\n",
            "Rarity: NORMAL\nShortsword\n",
        }
        local anyAllowed = false
        for _, rawProbe in ipairs(offhandProbes) do
            local okP, probe = pcall(function() return new("Item"):Item(rawProbe) end)
            if okP and probe and probe.base then
                local okV, valid = pcall(function() return b.itemsTab:IsItemValidForSlot(probe, "Weapon 2") end)
                if okV and valid then
                    anyAllowed = true
                    break
                end
            end
        end
        wep2Locked = not anyAllowed
    end

    local skillList = {}
    for idx, sg in ipairs(b.skillsTab.socketGroupList or {}) do
        -- v5.2.1 fix: skip weapon/item/node-granted implicit skills (e.g. Crossbow Shot) so
        -- read-back never duplicates granted weapon skills into user custom_skills!
        if not sg.source and not sg.sourceItem and not sg.sourceNode then
            local gems = {}
            for _, g in ipairs(sg.gemList or {}) do
                gems[#gems + 1] = serialize_gem_obj(g)
            end
            local wSet = 0
            if sg.set1 == true and sg.set2 == false and sg.set3 ~= true then wSet = 1
            elseif sg.set1 == false and sg.set2 == true and sg.set3 ~= true then wSet = 2
            elseif sg.set1 == false and sg.set2 == false and sg.set3 == true then wSet = 3 end
            skillList[#skillList + 1] = {
                index = idx,
                label = sg.label or "",
                enabled = sg.enabled ~= false,
                isMain = (idx == (ARC_BRIDGE.state.clearSkillIndex or b.mainSocketGroup or 1)),
                isBoss = (ARC_BRIDGE.state.bossSkillIndex ~= nil and idx == ARC_BRIDGE.state.bossSkillIndex),
                includeInFullDPS = (sg.includeInFullDPS == true),
                weaponSet = wSet,
                gems = gems,
            }
        end
    end

    local activeCfgSet = b.configTab and b.configTab.configSets and b.configTab.configSets[b.configTab.activeConfigSetId]
    local inp = (activeCfgSet and activeCfgSet.input) or (b.configTab and b.configTab.input) or {}
    return {
        className = opt_str(b.spec and b.spec.curClassName) or "",
        ascendancyName = b.spec.curAscendClassName or "",
        level = safe_u32(b.characterLevel or 1),
        treeVersion = b.spec.treeVersion or "1_0",
        allocatedPassives = safe_u32(normalPassives),
        allocatedAscendancy = safe_u32(ascPassives),
        clearSkillName = get_active_skill_name(b, ARC_BRIDGE.state.clearSkillIndex),
        bossSkillName = bossSkillName,
        bossDps = bossDps,
        bossDpsSingleFrag = bossDpsSingleFrag,
        bossPulseDps = bossPulseDps,
        bossProjCount = bossProjCount,
        bossDpsMerged = bossDpsMerged,
        metrics = metrics,
        equippedSlots = equippedSlots,
        activeSlots = activeSlots,
        weapon2Locked = wep2Locked,
        skills = skillList,
        config = {
            resistancePenalty = math.floor(safe_num(inp["resistancePenalty"], -60) + 0.5),
            autoResistancePenalty = (ARC_BRIDGE.state.autoResistancePenalty ~= false),
            enemyIsBoss = opt_str(inp["enemyIsBoss"]) or "None",
            enemyLevel = opt_num(inp["enemyLevel"]) and safe_u32(inp["enemyLevel"]) or nil,
            enemyDistance = safe_u32(inp["enemyDistance"] or 40),
            fullMana = inp["conditionFullMana"] == true,
            onslaught = inp["buffOnslaught"] == true,
            leeching = inp["conditionLeeching"] == true,
            enemyShocked = inp["conditionEnemyShocked"] == true,
            enemyBlinded = inp["conditionEnemyBlinded"] == true,
            moving = inp["conditionMoving"] == true,
            useFrenzyCharges = inp["useFrenzyCharges"] == true,
            frenzyCharges = opt_num(inp["overrideFrenzyCharges"]) and safe_u32(inp["overrideFrenzyCharges"]) or nil,
            usePowerCharges = inp["usePowerCharges"] == true,
            powerCharges = opt_num(inp["overridePowerCharges"]) and safe_u32(inp["overridePowerCharges"]) or nil,
            useEnduranceCharges = inp["useEnduranceCharges"] == true,
            enduranceCharges = opt_num(inp["overrideEnduranceCharges"]) and safe_u32(inp["overrideEnduranceCharges"]) or nil,
            rage = opt_num(inp["multiplierRage"]) and safe_u32(inp["multiplierRage"]) or nil,
            shockEffect = opt_num(inp["conditionShockEffect"]) and safe_u32(inp["conditionShockEffect"]) or nil,
            enemyFireExposure = inp["conditionEnemyFireExposure"] == true,
            enemyColdExposure = inp["conditionEnemyColdExposure"] == true,
            enemyLightningExposure = inp["conditionEnemyLightningExposure"] == true,
            enemyArmourBroken = inp["conditionEnemyArmourBroken"] == true,
            tailwindStacks = opt_num(inp["multiplierTailwind"]) and safe_u32(inp["multiplierTailwind"]) or nil,
            arcaneSurge = inp["buffArcaneSurge"] == true,
            customMods = extract_custom_mods(b),
            importedConfigInputs = (type(ARC_BRIDGE.state.importedConfigInputs) == "table") and ARC_BRIDGE.state.importedConfigInputs or {},
        },
        syncMs = safe_u32(ARC_BRIDGE.state.lastSyncMs),
    }
end

local function get_string_id_map(spec)
    if ARC_BRIDGE.state.stringIdToNodeId and ARC_BRIDGE.state.stringIdTreeVer == spec.treeVersion then
        return ARC_BRIDGE.state.stringIdToNodeId
    end
    local m = {}
    for nid, node in pairs(spec.tree.nodes or {}) do
        if type(node) == "table" and type(node.stringId) == "string" and node.stringId ~= "" then
            m[node.stringId] = nid
        end
    end
    ARC_BRIDGE.state.stringIdToNodeId = m
    ARC_BRIDGE.state.stringIdTreeVer = spec.treeVersion
    return m
end

-- v7.0.7: Visible real passive nodes (keeps Ascendancy free notables like Blood Mage's Sanguimancy,
-- Smith's Masterwork & Sacred Unity while excluding hidden campaign quest reward nodes!)
local function is_exportable_tree_node(node)
    if type(node) ~= "table" then return false end
    if node.type == "OnlyImage" then return false end
    if node.isQuestReward then return false end
    if node.isFreeAllocate and not (node.ascendancyName and node.ascendancyName ~= "") then
        return false
    end
    return true
end

-- v7.0.7: Map non-colliding isSwitchable option alt IDs (e.g. Witch 17306 -> 4739, 10941 -> 64046)
-- back to their canonical tree slot ID so external exporters emitting option IDs still align 1-to-1!
local function get_switchable_alt_id_map(tree)
    if not tree or type(tree.nodes) ~= "table" then return {} end
    if ARC_BRIDGE.state.switchAltIdMap and ARC_BRIDGE.state.switchAltIdTreeVer == tree.treeVersion then
        return ARC_BRIDGE.state.switchAltIdMap
    end
    local altMap = {}
    for nid, node in pairs(tree.nodes) do
        if type(nid) == "number" and type(node) == "table" and node.isSwitchable and type(node.options) == "table" then
            for _, opt in pairs(node.options) do
                local altId = type(opt) == "table" and tonumber(opt.id) or nil
                if altId and altId ~= nid and tree.nodes[altId] == nil then
                    altMap[altId] = nid
                end
            end
        end
    end
    ARC_BRIDGE.state.switchAltIdMap = altMap
    ARC_BRIDGE.state.switchAltIdTreeVer = tree.treeVersion
    return altMap
end

local function lookup_gem_by_game_id(b, gameId)
    if not gameId or gameId == "" or not b.data or not b.data.gemsByGameId then
        return nil
    end
    local candidates = {
        gameId,
        gameId:gsub("/Gems/", "/Gem/"),
        gameId:gsub("/Gem/", "/Gems/"),
    }
    for _, cid in ipairs(candidates) do
        local variants = b.data.gemsByGameId[cid]
        if type(variants) == "table" then
            for _, g in pairs(variants) do
                if g then return g end
            end
        end
    end
    return nil
end

-- v7.0.9: Deterministic gem resolver that handles PoE 2 1.0 duplicate-name gems where
-- PoB2's FindSkillGem returns "Ambiguous gem name" (e.g. Skeletal Sniper, Elemental Penetration)
-- AND disambiguates Active vs Support gems sharing a name (e.g. Unleash Support vs Staff Unleash).
local function resolve_gem_by_name_safe(b, gName, preferSupport)
    if not gName or not gName:match("%S") then return nil end
    local lo = gName:lower()
    local exactMatches = {}
    for _, gd in pairs((b and b.data and b.data.gems) or {}) do
        if type(gd) == "table" and type(gd.name) == "string" and gd.name:lower() == lo then
            local ge = gd.grantedEffect
            local isItemOrTree = (gd.uniqueTriggered == true)
                or (ge and (ge.fromItem == true or ge.fromTree == true))
            if not isItemOrTree then
                exactMatches[#exactMatches + 1] = gd
            end
        end
    end
    if #exactMatches > 0 then
        local function is_sup_gem(gd)
            return (type(gd.tags) == "table" and gd.tags.support == true) or gd.gemType == "Support"
        end
        local function rank_gem(gd)
            local score = 0
            if preferSupport ~= nil and is_sup_gem(gd) == preferSupport then
                score = score + 100
            end
            local idLo = tostring(gd.id or ""):lower()
            local gidLo = tostring(gd.gameId or ""):lower()
            local cleanName = lo:gsub("[^a-z0-9]", "")
            if cleanName ~= "" and (gidLo:find(cleanName, 1, true) or idLo:find(cleanName, 1, true)) then
                score = score + 25
            end
            if (gd.Tier or 0) > 0 then score = score + 5 end
            return score
        end
        table.sort(exactMatches, function(a, c)
            local ra, rc = rank_gem(a), rank_gem(c)
            if ra ~= rc then return ra > rc end
            return tostring(a.id or "") < tostring(c.id or "")
        end)
        return exactMatches[1]
    end
    local _, found = b.skillsTab:FindSkillGem(gName)
    return found
end

function ARC_BRIDGE.sync_character(req)
    local t0 = GetTime()
    req = type(req) == "table" and req or {}
    arc_new_build()
    ARC_BRIDGE.state.mirroredSwapSlots = false
    local b = __mainObject__.main.modes["BUILD"]
    build = b

    b.characterLevel = math.max(1, math.min(100, math.floor(opt_num(req.level) or 1)))
    b.characterLevelAutoMode = false

    -- 1. Class, Ascendancy, Level, and Passive Tree nodes (numeric IDs AND/OR .build stringIds!)
    local classId, ascId = resolve_class_ids(b.spec, req.className, req.ascendancyName)
    local altIdMap = get_switchable_alt_id_map(b.spec and b.spec.tree)
    local nodeIds = {}
    local seenNode = {}
    if type(req.passiveNodeIds) == "table" then
        for _, nid in ipairs(req.passiveNodeIds) do
            local n = opt_num(nid)
            if n and altIdMap[n] then n = altIdMap[n] end
            if n and not seenNode[n] then
                seenNode[n] = true
                nodeIds[#nodeIds + 1] = n
            end
        end
    end
    if type(req.questRewardNodeIds) == "table" then
        for _, nid in ipairs(req.questRewardNodeIds) do
            local n = opt_num(nid)
            if n and not seenNode[n] then
                seenNode[n] = true
                nodeIds[#nodeIds + 1] = n
            end
        end
    end
    local strMap = nil
    if type(req.passiveStringIds) == "table" and #req.passiveStringIds > 0 then
        strMap = get_string_id_map(b.spec)
        for _, sid in ipairs(req.passiveStringIds) do
            local s = opt_str(sid)
            local nid = s and strMap[s]
            if nid and not seenNode[nid] then
                seenNode[nid] = true
                nodeIds[#nodeIds + 1] = nid
            end
        end
    end

    local weaponSets = {}
    if type(req.passiveWeaponSets) == "table" then
        for k, wsVal in pairs(req.passiveWeaponSets) do
            local wsNum = opt_num(wsVal)
            if wsNum and (wsNum == 1 or wsNum == 2 or wsNum == 3) then
                local nid = tonumber(k)
                if nid and altIdMap[nid] then nid = altIdMap[nid] end
                if not nid then
                    strMap = strMap or get_string_id_map(b.spec)
                    nid = strMap[k]
                end
                if nid then
                    weaponSets[nid] = wsNum
                end
            end
        end
    end

    local variantOverrides = {}
    if type(req.variantOverrides) == "table" then
        for nidStr, effRaw in pairs(req.variantOverrides) do
            local nid = tonumber(nidStr)
            local effId = opt_num(effRaw)
            if nid and effId and effId > 0 then
                variantOverrides[nid] = { variantEffectId = effId }
            end
        end
    end

    if #nodeIds > 0 then
        b.spec:ImportFromNodeList(nil, classId, ascId, 0, nodeIds, weaponSets, variantOverrides, {})
        local anyAttrOverride = false
        if type(req.attributeOverrides) == "table" then
            for nidStr, attrRaw in pairs(req.attributeOverrides) do
                local nid = tonumber(nidStr)
                local attrName = normalize_attr_name(attrRaw)
                if nid and attrName and b.spec.GetAttributeIndexForNodeId then
                    local attrIdx = b.spec:GetAttributeIndexForNodeId(nid, attrName)
                    if attrIdx and attrIdx > 0 then
                        b.spec:SwitchAttributeNode(nid, attrIdx)
                        anyAttrOverride = true
                    end
                end
            end
        end
        if type(req.passiveStringAttrOverrides) == "table" then
            strMap = strMap or get_string_id_map(b.spec)
            for sid, attrRaw in pairs(req.passiveStringAttrOverrides) do
                local nid = strMap[sid]
                local attrName = normalize_attr_name(attrRaw)
                if nid and attrName and b.spec.GetAttributeIndexForNodeId then
                    local attrIdx = b.spec:GetAttributeIndexForNodeId(nid, attrName)
                    if attrIdx and attrIdx > 0 then
                        b.spec:SwitchAttributeNode(nid, attrIdx)
                        anyAttrOverride = true
                    end
                end
            end
        end
        -- Default any allocated Attribute travel node missing from hashOverrides to option 1 (Strength)
        -- matching PassiveSpec.lua:1126 so manually allocated Attribute nodes never evaluate as +0!
        if b.spec.SwitchAttributeNode then
            local hashOv = b.spec.hashOverrides or {}
            local missingAttrNids = {}
            for nid, node in pairs(b.spec.allocNodes or {}) do
                if type(node) == "table" and node.isAttribute and not hashOv[nid] then
                    missingAttrNids[#missingAttrNids + 1] = nid
                end
            end
            for _, nid in ipairs(missingAttrNids) do
                local okSw = pcall(function() b.spec:SwitchAttributeNode(nid, 1) end)
                if okSw then
                    anyAttrOverride = true
                end
            end
        end
        if anyAttrOverride then
            b.spec:BuildAllDependsAndPaths()
        end
    else
        b.spec:SelectClass(classId)
        b.spec:SelectAscendClass(ascId)
    end

    -- Refresh tree jewel sockets so any equipped jewels bind cleanly
    if b.itemsTab.UpdateSockets then
        pcall(function() b.itemsTab:UpdateSockets() end)
    end

    -- 2. Equip all gear slots using literal PoB2 new("Item"):Item(raw), guarding item.base!
    if type(req.equippedGear) == "table" then
        -- Collect sorted allocated tree Jewel sockets so ordinal "Jewel1".."JewelN" / "Jewel 1".."Jewel N" bind cleanly!
        local allocatedJewelSlots = {}
        for sName, slot in pairs(b.itemsTab.slots or {}) do
            if type(sName) == "string" and slot.nodeId and not slot.inactive
                and b.spec and b.spec.allocNodes and b.spec.allocNodes[slot.nodeId] then
                allocatedJewelSlots[#allocatedJewelSlots + 1] = { name = sName, nodeId = slot.nodeId }
            end
        end
        table.sort(allocatedJewelSlots, function(a, c) return a.nodeId < c.nodeId end)

        -- Equip Weapon 1* before Weapon 2* & other gear, then update sockets before equipping Jewels!
        local orderedSlots = {}
        for rawSlot, rawText in pairs(req.equippedGear) do
            if type(rawText) == "string" and rawText:match("%S") then
                local slotName = normalize_slot_name(rawSlot)
                if type(rawSlot) == "string" then
                    local jOrd = rawSlot:match("^[Jj]ewel%s*(%d+)$")
                    if jOrd then
                        local jNum = tonumber(jOrd)
                        local directName = jNum and ("Jewel " .. tostring(jNum)) or nil
                        if directName and b.itemsTab.slots[directName] then
                            slotName = directName
                        elseif jNum and allocatedJewelSlots[jNum] then
                            slotName = allocatedJewelSlots[jNum].name
                        end
                    end
                end
                local prio = 1
                if slotName == "Weapon 1" or slotName == "Weapon 1 Swap" or slotName == "Weapon 1 Set 3" then
                    prio = 0
                elseif type(slotName) == "string" and (slotName:find("^Jewel ") or slotName:find("Jewel Socket", 1, true)) then
                    prio = 2
                end
                orderedSlots[#orderedSlots + 1] = { slotName = slotName, rawText = rawText, prio = prio }
            end
        end
        table.sort(orderedSlots, function(a, b2)
            if a.prio ~= b2.prio then return a.prio < b2.prio end
            return tostring(a.slotName or "") < tostring(b2.slotName or "")
        end)

        local permissiveFlags = {
            giantsBlood = true,
            instrumentsOfPower = true,
            lordOfTheWilds = true,
            arcaneArchery = true,
        }
        local updatedItemSockets = false
        for _, entry in ipairs(orderedSlots) do
            if entry.prio == 2 and not updatedItemSockets then
                updatedItemSockets = true
                if b.itemsTab.UpdateSockets then
                    pcall(function() b.itemsTab:UpdateSockets() end)
                end
            end
            local ok, item = pcall(function() return new("Item"):Item(entry.rawText) end)
            if ok and item and item.base then
                local targetSlot = entry.slotName or item:GetPrimarySlot()
                if targetSlot == "Focus" then targetSlot = "Weapon 2" end
                local slotObj = targetSlot and b.itemsTab.slots[targetSlot]
                if slotObj and b.itemsTab:IsItemValidForSlot(item, targetSlot, nil, permissiveFlags) then
                    b.itemsTab:AddItem(item, true)
                    slotObj:SetSelItemId(item.id)
                    if slotObj.nodeId and b.spec and b.spec.jewels then
                        b.spec.jewels[slotObj.nodeId] = item.id
                    end
                end
            end
        end
        -- C1 fix: Mirror Weapon 1/2 into Weapon 1 Swap / Weapon 2 Swap ONLY when BOTH Swap slots are empty
        -- (no explicit Set II loadout supplied), matching PoE 2's locked weapon across Sets I & II without
        -- illegally pairing a Set I offhand alongside an explicit Set II 2H weapon!
        local w1s = b.itemsTab.slots["Weapon 1 Swap"]
        local w2s = b.itemsTab.slots["Weapon 2 Swap"]
        local mirroredSwapSlots = false
        if (not w1s or not w1s.selItemId or w1s.selItemId == 0) and (not w2s or not w2s.selItemId or w2s.selItemId == 0) then
            for _, baseSlot in ipairs({ "Weapon 1", "Weapon 2" }) do
                local bs = b.itemsTab.slots[baseSlot]
                local ss = b.itemsTab.slots[baseSlot .. " Swap"]
                if bs and ss and bs.selItemId and bs.selItemId > 0 then
                    ss:SetSelItemId(bs.selItemId)
                    mirroredSwapSlots = true
                end
            end
        end
        ARC_BRIDGE.state.mirroredSwapSlots = mirroredSwapSlots
    end

    -- 3. Configure skills (clear skill, optional boss skill, spirit auras/heralds)
    b.skillsTab.socketGroupList = {}
    b.skillsTab.defaultGemLevel = "characterLevel"
    ARC_BRIDGE.state.clearSkillIndex = 1
    ARC_BRIDGE.state.bossSkillIndex = nil

    if type(req.skills) == "table" and #req.skills > 0 then
        for _, groupReq in ipairs(req.skills) do
            if type(groupReq) == "table" then
                local wsBind = opt_num(groupReq.weaponSet) or 0
                local sg = {
                    label = opt_str(groupReq.label) or "",
                    enabled = (groupReq.enabled ~= false),
                    includeInFullDPS = (groupReq.includeInFullDPS == true),
                    mainActiveSkill = 1,
                    mainActiveSkillCalcs = 1,
                    set1 = (wsBind == 0 or wsBind == 1),
                    set2 = (wsBind == 0 or wsBind == 2),
                    set3 = (wsBind == 0 or wsBind == 3),
                    gemList = {},
                }
                if type(groupReq.gems) == "table" then
                    for gIdx, g in ipairs(groupReq.gems) do
                        if type(g) == "table" then
                            local gGameId = opt_str(g.gameId)
                            local gName = opt_str(g.name)
                            local gemData = gGameId and lookup_gem_by_game_id(b, gGameId) or nil
                            if not gemData and gName and gName:match("%S") then
                                if gName:match("^Spectre:") then
                                    gemData = lookup_gem_by_game_id(b, "Metadata/Items/Gems/SkillGemSummonSpectre")
                                elseif gName:match("^Companion:") then
                                    gemData = lookup_gem_by_game_id(b, "Metadata/Items/Gems/SkillGemSummonBeast")
                                end
                                if not gemData then
                                    gemData = resolve_gem_by_name_safe(b, gName, gIdx > 1)
                                end
                            end
                            local reqLvl = opt_num(g.level)
                            local gemLevel = 10
                            if reqLvl and reqLvl > 0 then
                                gemLevel = reqLvl
                            elseif gemData and gemData.grantedEffect then
                                local okLvl, autoLvl = pcall(function() return b.skillsTab:ProcessGemLevel(gemData) end)
                                gemLevel = (okLvl and type(autoLvl) == "number" and autoLvl > 0) and autoLvl or (gemData.naturalMaxLevel or 10)
                            end
                            local gemCount = math.max(1, math.min(30, math.floor(opt_num(g.count) or 1)))
                            local gemEntry = nil
                            if gemData then
                                local resolvedNameSpec = gemData.name
                                if gName and (gName:match("^Spectre:") or gName:match("^Companion:")) and not gName:find("{0}", 1, true) then
                                    resolvedNameSpec = gName
                                end
                                gemEntry = {
                                    gemId = gemData.id,
                                    skillId = gemData.grantedEffectId,
                                    nameSpec = resolvedNameSpec,
                                    level = gemLevel,
                                    quality = opt_num(g.quality) or 0,
                                    enabled = (g.enabled ~= false),
                                    enableGlobal1 = true,
                                    enableGlobal2 = true,
                                    count = gemCount,
                                }
                            elseif gName and gName:match("%S") then
                                gemEntry = {
                                    nameSpec = gName,
                                    level = gemLevel,
                                    quality = opt_num(g.quality) or 0,
                                    enabled = (g.enabled ~= false),
                                    enableGlobal1 = true,
                                    enableGlobal2 = true,
                                    count = gemCount,
                                }
                            end
                            if gemEntry then
                                local sm = opt_str(g.skillMinion)
                                if sm then
                                    gemEntry.skillMinion = sm
                                    gemEntry.skillMinionCalcs = sm
                                    local minionsTbl = (b.data and b.data.minions) or (data and data.minions)
                                    if type(minionsTbl) ~= "table" or minionsTbl[sm] ~= nil then
                                        local ns = gemEntry.nameSpec or ""
                                        local geName = (gemData and gemData.grantedEffect and gemData.grantedEffect.name) or ""
                                        local targetList = nil
                                        if gemEntry.skillId == "SummonSpectrePlayer" or ns:match("^Spectre:") or geName:match("^Spectre") then
                                            b.spectreList = b.spectreList or {}
                                            targetList = b.spectreList
                                        elseif gemEntry.skillId == "SummonBeastPlayer" or ns:match("^Companion:") or ns:match("^Tame Beast") or geName:match("^Companion") then
                                            b.beastList = b.beastList or {}
                                            targetList = b.beastList
                                        end
                                        if targetList then
                                            local exists = false
                                            for _, ex in ipairs(targetList) do
                                                if ex == sm then exists = true; break end
                                            end
                                            if not exists then
                                                targetList[#targetList + 1] = sm
                                            end
                                        end
                                    end
                                end
                                local sms = opt_num(g.skillMinionSkill)
                                if sms and sms >= 1 then
                                    local smsInt = math.floor(sms)
                                    gemEntry.skillMinionSkill = smsInt
                                    gemEntry.skillMinionSkillCalcs = smsInt
                                end
                                sg.gemList[#sg.gemList + 1] = gemEntry
                            end
                        end
                    end
                end
                if #sg.gemList > 0 then
                    b.skillsTab:ProcessSocketGroup(sg)
                    table.insert(b.skillsTab.socketGroupList, sg)
                    local sgIdx = #b.skillsTab.socketGroupList
                    local role = (opt_str(groupReq.role) or ""):lower()
                    if role == "clear" or role == "main" then
                        ARC_BRIDGE.state.clearSkillIndex = sgIdx
                    elseif role == "boss" then
                        ARC_BRIDGE.state.bossSkillIndex = sgIdx
                    end
                end
            end
        end
    end

    -- 4. Auto-detect a linked secondary Boss skill if none was explicitly tagged role="boss"
    if ARC_BRIDGE.state.bossSkillIndex == nil then
        ARC_BRIDGE.state.bossSkillIndex = auto_detect_boss_skill_index(b, ARC_BRIDGE.state.clearSkillIndex)
    end

    -- 5. Apply combat config & campaign quest bonuses
    apply_combat_config(b, req.config)

    -- 5. Build & warm calculators (single OnFrame pass!), then enforce keystone-aware weapon slot validation (R2)
    refresh_warm_calculators()
    if b.itemsTab.ValidateWeaponSlots then
        local okVal, changed = pcall(function() return b.itemsTab:ValidateWeaponSlots() end)
        if okVal and changed then
            if ARC_BRIDGE.state.mirroredSwapSlots then
                local w2 = b.itemsTab.slots["Weapon 2"]
                local w2s = b.itemsTab.slots["Weapon 2 Swap"]
                if w2 and w2s and (not w2.selItemId or w2.selItemId == 0) then
                    w2s:SetSelItemId(0)
                end
            end
            refresh_warm_calculators()
        end
    end
    ARC_BRIDGE.state.lastSyncMs = GetTime() - t0
    ARC_BRIDGE.state.totalCalcs = ARC_BRIDGE.state.totalCalcs + 1
    collectgarbage("step", 200)

    return ARC_BRIDGE.get_character_sheet()
end

function ARC_BRIDGE.update_config(cfg)
    local t0 = GetTime()
    local b = __mainObject__.main.modes["BUILD"]
    apply_combat_config(b, cfg)
    refresh_warm_calculators()
    ARC_BRIDGE.state.lastSyncMs = GetTime() - t0
    ARC_BRIDGE.state.totalCalcs = ARC_BRIDGE.state.totalCalcs + 1
    return ARC_BRIDGE.get_character_sheet()
end

-- Export shared internal helpers for downstream bridge modules
B.get_string_id_map = get_string_id_map
B.is_exportable_tree_node = is_exportable_tree_node
B.get_switchable_alt_id_map = get_switchable_alt_id_map
B.lookup_gem_by_game_id = lookup_gem_by_game_id
