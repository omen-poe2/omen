-- Omen v7.3 - Embedded PoB2 Lua Bridge: Slot Weights, Uniques, Runes, Anoints, Tree & Gems
local B = ... or (ARC_BRIDGE and ARC_BRIDGE._internal) or {}

local opt_str = B.opt_str
local opt_num = B.opt_num
local safe_num = B.safe_num
local safe_u32 = B.safe_u32
local safe_i64 = B.safe_i64
local round_n = B.round_n
local get_trade_helpers = B.get_trade_helpers
local load_query_mods = B.load_query_mods
local normalize_slot_name = B.normalize_slot_name
local extract_output_metrics = B.extract_output_metrics
local eval_boss_skill = B.eval_boss_skill
local refresh_warm_calculators = B.refresh_warm_calculators
local get_active_skill_name = B.get_active_skill_name
local get_string_id_map = B.get_string_id_map
local is_exportable_tree_node = B.is_exportable_tree_node
local compute_pct_delta = B.compute_pct_delta
local grade_delta = B.grade_delta
local get_valid_candidate_slots = B.get_valid_candidate_slots
local mode_weights_lua = B.mode_weights_lua
local compute_goal_mode_bonus = B.compute_goal_mode_bonus or function() return 0.0 end
local resolve_boss_rep_slot = B.resolve_boss_rep_slot
local max_natural_sockets = B.max_natural_sockets
local item_uses_soul_core = B.item_uses_soul_core
local rune_limit_key = B.rune_limit_key
local collect_equipped_augment_limits = B.collect_equipped_augment_limits
local list_applicable_runes = B.list_applicable_runes
local compute_effective_ehp_delta = B.compute_effective_ehp_delta
local check_item_limit_blocker = B.check_item_limit_blocker
local is_shield_type = B.is_shield_type or function(t, base)
    if t == "Shield" or t == "Buckler" or t == "Tower Shield" or t == "Crest Shield" or t == "Targe" then
        return true
    end
    return type(base) == "table" and type(base.tags) == "table" and base.tags.shield == true
end

local function safe_dps_pct_delta(baseDps, newDps)
    if safe_num(baseDps, 0) <= 0.001 then
        return 0.0
    end
    return compute_pct_delta(baseDps, newDps)
end

local function safe_ehp_pct_delta(baseOut, newOut, baseM, newM, worstPct)
    local fn = compute_effective_ehp_delta or B.compute_effective_ehp_delta
    if fn then
        local _, ehpPct, fallbackPct = fn(baseOut, newOut, baseM, newM, worstPct)
        return ehpPct, fallbackPct
    end
    return compute_pct_delta(baseM and baseM.totalEhp, newM and newM.totalEhp), nil
end

local function is_advisor_melee_source(b, reqSource)
    if type(reqSource) ~= "table" then return false end
    if reqSource.source == "Item" then
        local it = reqSource.sourceItem
        local t = it and it.base and it.base.weapon and it.base.type
        return (t ~= nil and b and b.data and b.data.weaponTypeInfo
            and b.data.weaponTypeInfo[t] and b.data.weaponTypeInfo[t].melee == true) or false
    elseif reqSource.source == "Gem" then
        local gd = reqSource.sourceGem and reqSource.sourceGem.gemData
        return (gd and gd.tags and gd.tags.melee == true) or false
    end
    return false
end

local function check_advisor_attr_blocker(b, baseOut, newOut, baseM, nm, candItem, candSlotName)
    local mainEnv = ARC_BRIDGE.state.mainEnv or (b and b.calcsTab and b.calcsTab.mainEnv)
    local modDB = mainEnv and mainEnv.player and mainEnv.player.modDB
    local hasFlag = (modDB ~= nil and type(modDB.Flag) == "function")
    local ignoreAttrReq = (nm and nm.ignoreAttrReq == true)
        or (baseM and baseM.ignoreAttrReq == true)
        or (hasFlag and modDB:Flag(nil, "IgnoreAttributeRequirements") == true)
    if ignoreAttrReq then
        return false
    end
    local gemHighestAttr = (nm and nm.gemHighestAttr == true)
        or (baseM and baseM.gemHighestAttr == true)
        or (hasFlag and modDB:Flag(nil, "GemAttributeRequirementsSatisfiedByHighestAttribute") == true)
    local strSatisfiesMelee = (nm and nm.strSatisfiesMelee == true)
        or (baseM and baseM.strSatisfiesMelee == true)
        or (hasFlag and modDB:Flag(nil, "StrengthSatisfiesMeleeWeaponsAndSkills") == true)

    local highBase = math.max(baseM.str or 0, baseM.dex or 0, baseM.intel or 0)
    local highNew = math.max(nm.str or 0, nm.dex or 0, nm.intel or 0)

    if candItem and candItem.requirements then
        local baseSlotName = (candSlotName or ""):gsub(" Swap$", ""):gsub(" Set 3$", "")
        local isWep = candItem.base and (candItem.base.weapon ~= nil)
        local candIsMelee = isWep and b and b.data and b.data.weaponTypeInfo
            and b.data.weaponTypeInfo[candItem.base.type]
            and b.data.weaponTypeInfo[candItem.base.type].melee == true
        local mult = safe_num(
            isWep and (newOut and newOut.GlobalWeaponAttributeRequirements)
                or (newOut and newOut.GlobalItemAttributeRequirements),
            1.0
        )
        local cChecks = {
            { k = "Str", have = nm.str or 0, raw = safe_u32(candItem.requirements.strMod or candItem.requirements.str) },
            { k = "Dex", have = nm.dex or 0, raw = safe_u32(candItem.requirements.dexMod or candItem.requirements.dex) },
            { k = "Int", have = nm.intel or 0, raw = safe_u32(candItem.requirements.intMod or candItem.requirements.int) },
        }
        for _, cc in ipairs(cChecks) do
            local cReq = opt_num(newOut and newOut[cc.k .. "RequirementsOn" .. baseSlotName])
            if cReq == nil then
                cReq = math.floor(cc.raw * mult)
            end
            local cHave = cc.have
            if strSatisfiesMelee and candIsMelee and cc.k ~= "Str" then
                cHave = math.max(cHave, nm.str or 0)
            end
            if cReq > cHave then
                return true
            end
        end
    end

    local attrs = {
        { k = "Str", nHave = nm.str or 0, nReq = nm.reqStr or 0, bHave = baseM.str or 0, bReq = baseM.reqStr or 0 },
        { k = "Dex", nHave = nm.dex or 0, nReq = nm.reqDex or 0, bHave = baseM.dex or 0, bReq = baseM.reqDex or 0 },
        { k = "Int", nHave = nm.intel or 0, nReq = nm.reqInt or 0, bHave = baseM.intel or 0, bReq = baseM.reqInt or 0 },
    }
    for _, ac in ipairs(attrs) do
        if ac.nReq > 0 then
            local srcObj = newOut and newOut["Req" .. ac.k .. "Item"]
            local bSrcObj = baseOut and baseOut["Req" .. ac.k .. "Item"]
            local effHave = ac.nHave
            local effBaseHave = ac.bHave
            if gemHighestAttr then
                if srcObj and (srcObj.source == "Gem" or srcObj.source == "Support Gems") then
                    effHave = highNew
                end
                if bSrcObj and (bSrcObj.source == "Gem" or bSrcObj.source == "Support Gems") then
                    effBaseHave = highBase
                end
            end
            if strSatisfiesMelee and ac.k ~= "Str" then
                if srcObj and is_advisor_melee_source(b, srcObj) then
                    effHave = math.max(effHave, nm.str or 0)
                end
                if bSrcObj and is_advisor_melee_source(b, bSrcObj) then
                    effBaseHave = math.max(effBaseHave, baseM.str or 0)
                end
            end
            local newDef = math.max(0, ac.nReq - effHave)
            local baseDef = math.max(0, ac.bReq - effBaseHave)
            if newDef > 0 and newDef > baseDef then
                return true
            end
        end
    end
    return false
end

local function check_advisor_res_cap_break(baseM, nm, baseOut, newOut)
    local isCI = (newOut and newOut.ChaosInoculation == true)
        or (baseOut and baseOut.ChaosInoculation == true)
        or (nm.life == 1 and nm.chaosRes >= 100)
    local checks = {
        { b = baseM.fireRes, n = nm.fireRes, bCap = baseM.fireResMax, nCap = nm.fireResMax, allowBelow = true },
        { b = baseM.coldRes, n = nm.coldRes, bCap = baseM.coldResMax, nCap = nm.coldResMax, allowBelow = true },
        { b = baseM.lightRes, n = nm.lightRes, bCap = baseM.lightResMax, nCap = nm.lightResMax, allowBelow = true },
    }
    if not isCI then
        checks[4] = { b = baseM.chaosRes, n = nm.chaosRes, bCap = baseM.chaosResMax, nCap = nm.chaosResMax, allowBelow = false }
    end
    for _, rc in ipairs(checks) do
        local effCap = math.min(rc.bCap, rc.nCap)
        if rc.b >= rc.bCap and rc.n < effCap then
            return true
        elseif rc.allowBelow and rc.b < rc.bCap and (rc.n - rc.b) <= -10 then
            return true
        end
    end
    return false
end

-- Verbatim PoB2 TradeQueryGenerator.lua:160-175 antonym swap for invertOnNegative mods
local function swap_inverse(modLine)
    if modLine:match("increased") then
        modLine = modLine:gsub("([^ ]+) increased", "%1 reduced")
    elseif modLine:match("reduced") then
        modLine = modLine:gsub("([^ ]+) reduced", "%1 increased")
    elseif modLine:match("more") then
        modLine = modLine:gsub("([^ ]+) more", "%1 less")
    elseif modLine:match("less") then
        modLine = modLine:gsub("([^ ]+) less", "%1 more")
    elseif modLine:match("expires ([^ ]+) slower") then
        modLine = modLine:gsub("([^ ]+) slower", "%1 faster")
    elseif modLine:match("expires ([^ ]+) faster") then
        modLine = modLine:gsub("([^ ]+) faster", "%1 slower")
    end
    return modLine
end

local CATEGORY_DEFAULT_BASE = {
    ["Helmet"] = "Hooded Mask",
    ["Chest"] = "Waxed Jacket",
    ["Gloves"] = "Sectioned Bracers",
    ["Boots"] = "Embossed Boots",
    ["Amulet"] = "Lunar Amulet",
    ["Ring"] = "Sapphire Ring",
    ["Belt"] = "Linen Belt",
    ["Crossbow"] = "Intricate Crossbow",
    ["Bow"] = "Shortbow",
    ["Quarterstaff"] = "Wrapped Quarterstaff",
    ["Staff"] = "Chiming Staff",
    ["Wand"] = "Attuned Wand",
    ["Sceptre"] = "Rattling Sceptre",
    ["Spear"] = "Hardwood Spear",
    ["Flail"] = "Splintered Flail",
    ["1HMace"] = "Wooden Club",
    ["2HMace"] = "Felled Greatclub",
    ["1HSword"] = "Shortsword",
    ["2HSword"] = "Corroded Longsword",
    ["1HAxe"] = "Dull Hatchet",
    ["2HAxe"] = "Splitting Greataxe",
    ["Dagger"] = "Glass Shank",
    ["Claw"] = "Forked Claw",
    ["Talisman"] = "Changeling Talisman",
    ["Trap"] = "Basket Trap",
    ["Shield"] = "Splintered Tower Shield",
    ["TowerShield"] = "Splintered Tower Shield",
    ["CrestShield"] = "Blazon Crest Shield",
    ["Targe"] = "Hardwood Targe",
    ["Focus"] = "Twig Focus",
    ["Quiver"] = "Broadhead Quiver",
    ["Buckler"] = "Leather Buckler",
    ["Jewel"] = "Ruby",
    ["BaseJewel"] = "Ruby",
    ["Charm"] = "Thawing Charm",
    ["LifeFlask"] = "Lesser Life Flask",
    ["ManaFlask"] = "Lesser Mana Flask",
    ["1HWeapon"] = "Wooden Club",
    ["2HWeapon"] = "Intricate Crossbow",
}

local CATEGORY_BASELIST_KEY = {
    ["Helmet"] = "Helmet: Evasion/Energy Shield",
    ["Chest"] = "Body Armour: Evasion/Energy Shield",
    ["Gloves"] = "Gloves: Evasion",
    ["Boots"] = "Boots: Evasion",
    ["Amulet"] = "Amulet",
    ["Ring"] = "Ring",
    ["Belt"] = "Belt",
    ["Crossbow"] = "Crossbow",
    ["Bow"] = "Bow",
    ["Quarterstaff"] = "Quarterstaff",
    ["Staff"] = "Staff",
    ["Wand"] = "Wand",
    ["Sceptre"] = "Sceptre",
    ["Spear"] = "Spear",
    ["Flail"] = "Flail",
    ["1HMace"] = "One Hand Mace",
    ["2HMace"] = "Two Hand Mace",
    ["1HSword"] = "One Hand Sword",
    ["2HSword"] = "Two Hand Sword",
    ["1HAxe"] = "One Hand Axe",
    ["2HAxe"] = "Two Hand Axe",
    ["Dagger"] = "Dagger",
    ["Claw"] = "Claw",
    ["Talisman"] = "Talisman",
    ["Trap"] = "Trap",
    ["Shield"] = "Tower Shield: Armour",
    ["TowerShield"] = "Tower Shield: Armour",
    ["CrestShield"] = "Crest Shield: Armour/Energy Shield",
    ["Targe"] = "Targe: Armour/Evasion",
    ["Focus"] = "Focus",
    ["Quiver"] = "Quiver",
    ["Buckler"] = "Buckler: Evasion",
    ["Jewel"] = "Jewel",
    ["BaseJewel"] = "Jewel",
    ["Charm"] = "Charm",
    ["LifeFlask"] = "Flask: Life",
    ["ManaFlask"] = "Flask: Mana",
    ["1HWeapon"] = "One Hand Mace",
    ["2HWeapon"] = "Crossbow",
}

local CATEGORY_BASELIST_LEGACY_KEY = {
    ["Quarterstaff"] = "Staff: Warstaff",
    ["Shield"] = "Shield: Armour",
    ["TowerShield"] = "Shield: Armour",
    ["CrestShield"] = "Shield: Armour/Energy Shield",
    ["Targe"] = "Shield: Armour/Evasion",
    ["Buckler"] = "Shield: Evasion",
}

local ARMOUR_DEFENCE_BASES = {
    ["Helmet"] = {
        ["Armour"] = "Rusted Greathelm",
        ["Evasion"] = "Shabby Hood",
        ["Energy Shield"] = "Twig Circlet",
        ["Armour/Evasion"] = "Brimmed Helm",
        ["Armour/Energy Shield"] = "Iron Crown",
        ["Evasion/Energy Shield"] = "Hewn Mask",
    },
    ["Chest"] = {
        ["Armour"] = "Rusted Cuirass",
        ["Evasion"] = "Leather Vest",
        ["Energy Shield"] = "Tattered Robe",
        ["Armour/Evasion"] = "Chain Mail",
        ["Armour/Energy Shield"] = "Pilgrim Vestments",
        ["Evasion/Energy Shield"] = "Hermit Garb",
    },
    ["Gloves"] = {
        ["Armour"] = "Stocky Mitts",
        ["Evasion"] = "Suede Bracers",
        ["Energy Shield"] = "Torn Gloves",
        ["Armour/Evasion"] = "Ringmail Gauntlets",
        ["Armour/Energy Shield"] = "Rope Cuffs",
        ["Evasion/Energy Shield"] = "Gauze Wraps",
    },
    ["Boots"] = {
        ["Armour"] = "Rough Greaves",
        ["Evasion"] = "Rawhide Boots",
        ["Energy Shield"] = "Straw Sandals",
        ["Armour/Evasion"] = "Mail Sabatons",
        ["Armour/Energy Shield"] = "Padded Leggings",
        ["Evasion/Energy Shield"] = "Frayed Shoes",
    },
}

local function infer_armour_defence_subtype(b)
    local out = ARC_BRIDGE.state.calcBase or (b and b.calcsTab and b.calcsTab.mainOutput) or {}
    local arm = math.max(0, safe_num(out.Armour, 0))
    local ev = math.max(0, safe_num(out.Evasion, 0))
    local es = math.max(0, safe_num(out.EnergyShield, 0))
    local str = math.max(0, safe_num(out.Str, 0))
    local dex = math.max(0, safe_num(out.Dex, 0))
    local intel = math.max(0, safe_num(out.Int, 0))

    local defSum = arm + ev + es
    local attrSum = str + dex + intel
    local sW, dW, iW = 0, 0, 0
    if defSum > 10 then
        sW = sW + (arm / defSum) * 0.65
        dW = dW + (ev / defSum) * 0.65
        iW = iW + (es / defSum) * 0.65
        if attrSum > 0 then
            sW = sW + (str / attrSum) * 0.35
            dW = dW + (dex / attrSum) * 0.35
            iW = iW + (intel / attrSum) * 0.35
        end
    elseif attrSum > 0 then
        sW = str / attrSum
        dW = dex / attrSum
        iW = intel / attrSum
    else
        local cls = (b and b.spec and b.spec.curClassName) or ""
        if cls == "Warrior" then return "Armour"
        elseif cls == "Ranger" or cls == "Huntress" then return "Evasion"
        elseif cls == "Witch" or cls == "Sorceress" then return "Energy Shield"
        elseif cls == "Mercenary" or cls == "Duelist" then return "Armour/Evasion"
        elseif cls == "Druid" then return "Armour/Energy Shield"
        elseif cls == "Monk" or cls == "Shadow" then return "Evasion/Energy Shield"
        end
        return "Armour/Evasion"
    end

    local ranked = {
        { k = "Armour", w = sW },
        { k = "Evasion", w = dW },
        { k = "Energy Shield", w = iW },
    }
    table.sort(ranked, function(a, c) return a.w > c.w end)
    local top1, top2 = ranked[1], ranked[2]
    if top2.w >= 0.28 and top1.w > 0 and (top2.w / top1.w) >= 0.60 then
        local pair = { [top1.k] = true, [top2.k] = true }
        if pair["Armour"] and pair["Evasion"] then return "Armour/Evasion" end
        if pair["Armour"] and pair["Energy Shield"] then return "Armour/Energy Shield" end
        if pair["Evasion"] and pair["Energy Shield"] then return "Evasion/Energy Shield" end
    end
    return top1.k
end

local function infer_default_weapon1_category(b)
    -- 1. Check active clear skill's weaponTypes / gem tags first
    local clearIdx = ARC_BRIDGE.state.clearSkillIndex or (b and b.mainSocketGroup) or 1
    local sg = b and b.skillsTab and b.skillsTab.socketGroupList and b.skillsTab.socketGroupList[clearIdx]
    local g1 = sg and sg.gemList and sg.gemList[1]
    local ge = g1 and ((g1.gemData and g1.gemData.grantedEffect) or (g1.skillId and b.data and b.data.skills and b.data.skills[g1.skillId]))
    local tags = g1 and g1.gemData and g1.gemData.tags or {}
    if ge and type(ge.weaponTypes) == "table" then
        local wtList = {}
        for wt, ok in pairs(ge.weaponTypes) do
            if ok then wtList[#wtList + 1] = wt end
        end
        if #wtList == 1 then
            local only = wtList[1]
            if only == "Crossbow" then return "Crossbow", "weapon.crossbow"
            elseif only == "Bow" then return "Bow", "weapon.bow"
            elseif only == "Quarterstaff" or only == "Warstaff" then return "Quarterstaff", "weapon.warstaff"
            elseif only == "Staff" then return "Staff", "weapon.staff"
            elseif only == "Spear" then return "Spear", "weapon.spear"
            elseif only == "Talisman" then return "Talisman", "weapon.talisman"
            elseif only == "Trap" then return "Trap", "weapon.trap"
            elseif only == "Flail" then return "Flail", "weapon.flail"
            elseif only == "Dagger" then return "Dagger", "weapon.dagger"
            elseif only == "Claw" then return "Claw", "weapon.claw"
            elseif only == "Two Hand Mace" then return "2HMace", "weapon.twomace"
            elseif only == "One Hand Mace" then return "1HMace", "weapon.onemace"
            elseif only == "Two Hand Sword" then return "2HSword", "weapon.twosword"
            elseif only == "One Hand Sword" then return "1HSword", "weapon.onesword"
            elseif only == "Two Hand Axe" then return "2HAxe", "weapon.twoaxe"
            elseif only == "One Hand Axe" then return "1HAxe", "weapon.oneaxe"
            end
        end
    end
    if tags.crossbow then return "Crossbow", "weapon.crossbow"
    elseif tags.bow then return "Bow", "weapon.bow"
    elseif tags.spear then return "Spear", "weapon.spear"
    elseif tags.trap then return "Trap", "weapon.trap"
    elseif tags.shapeshift or tags.talisman then return "Talisman", "weapon.talisman"
    end

    -- 2. Infer by PoE 2 1.0 character class
    local cls = (b and b.spec and b.spec.curClassName) or ""
    if cls == "Ranger" then return "Bow", "weapon.bow"
    elseif cls == "Sorceress" then return "Wand", "weapon.wand"
    elseif cls == "Witch" then
        if tags.minion then return "Sceptre", "weapon.sceptre" end
        return "Wand", "weapon.wand"
    elseif cls == "Monk" then return "Quarterstaff", "weapon.warstaff"
    elseif cls == "Warrior" then return "2HMace", "weapon.twomace"
    elseif cls == "Huntress" then return "Spear", "weapon.spear"
    elseif cls == "Druid" then return "Talisman", "weapon.talisman"
    elseif cls == "Duelist" then return "1HSword", "weapon.onesword"
    elseif cls == "Shadow" then return "Dagger", "weapon.dagger"
    elseif cls == "Mercenary" then return "Crossbow", "weapon.crossbow"
    end
    return "1HWeapon", "weapon.one"
end

local function resolve_blank_base(b, category, curItem)
    if curItem and curItem.baseName and curItem.baseName ~= "" then
        return curItem.baseName
    end
    -- For empty Armour slots, select a class/defence-appropriate blank base instead of always Evasion!
    if ARMOUR_DEFENCE_BASES[category] then
        local sub = infer_armour_defence_subtype(b)
        local defBase = ARMOUR_DEFENCE_BASES[category][sub]
        if defBase and b.data and b.data.itemBasesByName and b.data.itemBasesByName[defBase] then
            return defBase
        end
    end
    local mapped = CATEGORY_DEFAULT_BASE[category]
    if mapped and b.data and b.data.itemBasesByName and b.data.itemBasesByName[mapped] then
        return mapped
    end
    -- Dynamic fallback from PoB2's itemBaseLists so no category can ever fail
    if b.data and b.data.itemBaseLists then
        local listKey = CATEGORY_BASELIST_KEY[category] or category
        local legacyKey = CATEGORY_BASELIST_LEGACY_KEY[category]
        local list = b.data.itemBaseLists[listKey]
            or (legacyKey and b.data.itemBaseLists[legacyKey])
            or b.data.itemBaseLists[category]
        if list and list[1] and list[1].name then
            return list[1].name
        end
    end
    return nil
end

local PURE_RES_PRIORITY = {
    ["#% to fire resistance"] = true,
    ["#% to cold resistance"] = true,
    ["#% to lightning resistance"] = true,
    ["#% to chaos resistance"] = true,
    ["#% to all elemental resistances"] = true,
}

local function mod_priority_score(text, mode)
    local lo = text:lower()
    local sc = 10
    if PURE_RES_PRIORITY[lo] then sc = 125
    elseif lo:find("more spell damage") or lo:find("more spell .* damage") then sc = 122
    elseif lo:find("^adds # to # .* damage") then sc = 122
    elseif lo == "#% increased physical damage" or lo == "#% increased physical damage (local)" then sc = 121
    elseif lo == "# to maximum life" or lo:find("^# to maximum energy shield") then sc = 120
    elseif lo:find("increased movement speed") or lo:find("increased attack speed") or lo:find("increased cast speed") or lo:find("increased skill speed") then sc = 118
    elseif lo:find("level of all") then sc = 116
    elseif lo:find("increased spell damage") or lo:find("increased elemental damage") or lo:find("increased chaos damage") or lo:find("gain #% of damage as extra") or lo:find("damage with bow skills") or lo:find("additional projectile") or lo:find("additional bolt") then sc = 115
    elseif lo:find("critical hit chance") or lo:find("critical .*damage bonus") then sc = 114
    elseif lo:find("allies in your presence") or lo:find("minion") then sc = 112
    elseif lo:find("resistance") then sc = 105
    elseif lo:find("maximum life") or lo:find("energy shield") or lo:find("runic ward") then sc = 98
    elseif lo:find("physical damage") or lo:find("lightning damage") or lo:find("cold damage") or lo:find("fire damage") or lo:find("chaos damage") then sc = 94
    elseif lo:find("evasion") or lo:find("armour") or lo:find("spirit") or lo:find("deflect") or lo:find("block chance") then sc = 90
    elseif lo:find("accuracy") or lo:find("leech") or lo:find("strength") or lo:find("dexterity") or lo:find("intelligence") or lo:find("all attributes") then sc = 84
    elseif lo:find("mana") or lo:find("rarity") then sc = 60
    end

    if mode == "cap_resists" then
        if lo:find("resistance", 1, true) then sc = sc + 55 end
    elseif mode == "fix_spirit" then
        if lo:find("spirit", 1, true) then sc = sc + 65 end
    elseif mode == "max_ehp" or mode == "survival" or mode == "ehp" then
        if lo:find("maximum life", 1, true) or lo:find("energy shield", 1, true) or lo:find("armour", 1, true)
            or lo:find("evasion", 1, true) or lo:find("block", 1, true) or lo:find("deflect", 1, true)
            or lo:find("resistance", 1, true) or lo:find("ward", 1, true) then
            sc = sc + 35
        end
    elseif mode == "fix_sustain" then
        if lo:find("regenerat", 1, true) or lo:find("leech", 1, true) or lo:find("recharge", 1, true) or lo:find("mana", 1, true) then
            sc = sc + 60
        end
    elseif mode == "auto_fix" then
        if lo:find("resistance", 1, true) or lo:find("spirit", 1, true) or lo:find("regenerat", 1, true)
            or lo:find("leech", 1, true) or lo:find("movement speed", 1, true) then
            sc = sc + 20
        end
    end
    return sc
end

local function normalize_jewel_base(jb)
    local s = opt_str(jb)
    if not s then return nil end
    local lo = s:lower()
    if lo == "ruby" or lo == "strjewel" then return "Ruby"
    elseif lo == "emerald" or lo == "dexjewel" then return "Emerald"
    elseif lo == "sapphire" or lo == "intjewel" then return "Sapphire"
    end
    return nil
end

local CATEGORY_TO_BASE_TYPES = {
    ["Chest"] = { ["Body Armour"] = true },
    ["1HAxe"] = { ["One Hand Axe"] = true },
    ["2HAxe"] = { ["Two Hand Axe"] = true },
    ["1HSword"] = { ["One Hand Sword"] = true },
    ["2HSword"] = { ["Two Hand Sword"] = true },
    ["1HMace"] = { ["One Hand Mace"] = true },
    ["2HMace"] = { ["Two Hand Mace"] = true },
    ["1HWeapon"] = {
        ["Wand"] = true, ["Sceptre"] = true, ["One Hand Axe"] = true,
        ["One Hand Sword"] = true, ["One Hand Mace"] = true,
        ["Claw"] = true, ["Dagger"] = true, ["Spear"] = true, ["Flail"] = true,
    },
    ["2HWeapon"] = {
        ["Staff"] = true, ["Quarterstaff"] = true, ["Bow"] = true, ["Crossbow"] = true,
        ["Two Hand Axe"] = true, ["Two Hand Sword"] = true,
        ["Two Hand Mace"] = true, ["Talisman"] = true, ["Trap"] = true,
    },
    ["Shield"] = {
        ["Shield"] = true, ["Tower Shield"] = true, ["Crest Shield"] = true,
        ["Targe"] = true, ["Buckler"] = true,
    },
    ["TowerShield"] = { ["Tower Shield"] = true },
    ["CrestShield"] = { ["Crest Shield"] = true },
    ["Targe"] = { ["Targe"] = true },
    ["Buckler"] = { ["Buckler"] = true },
}

local function normalize_trade_api_category(category, tradeApiCat)
    if category == "TowerShield" or category == "CrestShield" or category == "Targe" or category == "Shield" then
        return "armour.shield"
    elseif category == "Buckler" then
        return "armour.buckler"
    elseif category == "Quarterstaff" then
        return "weapon.warstaff"
    end
    return tradeApiCat
end

local FOREIGN_SLOT_IDENTITY_TAGS = {
    ring = true,
    amulet = true,
    belt = true,
    gloves = true,
    boots = true,
    helmet = true,
    body_armour = true,
    shield = true,
    buckler = true,
    focus = true,
    quiver = true,
    wand = true,
    staff = true,
    warstaff = true,
    sceptre = true,
    bow = true,
    crossbow = true,
    sword = true,
    axe = true,
    mace = true,
    dagger = true,
    claw = true,
    spear = true,
    flail = true,
    talisman = true,
    trap = true,
    jewel = true,
    flask = true,
    charm = true,
}

local ALLOWED_SLOT_TAGS_FOR_CATEGORY = {
    ["Body Armour"] = { body_armour = true },
    ["Chest"] = { body_armour = true },
    ["Helmet"] = { helmet = true },
    ["Gloves"] = { gloves = true },
    ["Boots"] = { boots = true },
    ["Ring"] = { ring = true },
    ["Amulet"] = { amulet = true },
    ["Belt"] = { belt = true },
    ["Quiver"] = { quiver = true },
    ["Focus"] = { focus = true },
    ["Shield"] = { shield = true, buckler = true },
    ["TowerShield"] = { shield = true },
    ["CrestShield"] = { shield = true },
    ["Targe"] = { shield = true },
    ["Buckler"] = { shield = true, buckler = true },
    ["Wand"] = { wand = true },
    ["Staff"] = { staff = true },
    ["Quarterstaff"] = { staff = true, warstaff = true },
    ["Sceptre"] = { sceptre = true },
    ["Bow"] = { bow = true },
    ["Crossbow"] = { crossbow = true },
    ["1HSword"] = { sword = true },
    ["2HSword"] = { sword = true },
    ["One Hand Sword"] = { sword = true },
    ["Two Hand Sword"] = { sword = true },
    ["1HAxe"] = { axe = true },
    ["2HAxe"] = { axe = true },
    ["One Hand Axe"] = { axe = true },
    ["Two Hand Axe"] = { axe = true },
    ["1HMace"] = { mace = true },
    ["2HMace"] = { mace = true },
    ["One Hand Mace"] = { mace = true },
    ["Two Hand Mace"] = { mace = true },
    ["Dagger"] = { dagger = true },
    ["Claw"] = { claw = true },
    ["Spear"] = { spear = true },
    ["Flail"] = { flail = true },
    ["Talisman"] = { talisman = true },
    ["Trap"] = { trap = true },
    ["Jewel"] = { jewel = true },
    ["BaseJewel"] = { jewel = true },
    ["RadiusJewel"] = { jewel = true },
    ["AnyJewel"] = { jewel = true },
    ["Flask"] = { flask = true },
    ["LifeFlask"] = { flask = true },
    ["ManaFlask"] = { flask = true },
    ["Charm"] = { charm = true },
}

-- Prevents PoE 2's 0-Evasion -> ~14% Evade EHP mirage from making flat Evasion
-- outscore real Energy Shield, Armour, Resists, or Damage on non-Evasion builds.
local function damp_evasion_ehp_mirage(refM, baseM, afterM, maxPct, ehpPct, modText)
    if not refM or not baseM or not afterM then return ehpPct end
    if ehpPct <= 2.0 or maxPct > 0.35 then return ehpPct end
    local refEv = safe_num(refM.evasion, 0)
    local refEs = safe_num(refM.energyShield, 0)
    local refAr = safe_num(refM.armour, 0)
    if refEv >= 600 or (refEs < 1200 and refAr < 1200) then
        return ehpPct
    end
    local dEv = safe_num(afterM.evasion, 0) - safe_num(baseM.evasion, 0)
    local dEs = safe_num(afterM.energyShield, 0) - safe_num(baseM.energyShield, 0)
    local dLife = safe_num(afterM.life, 0) - safe_num(baseM.life, 0)
    local dAr = safe_num(afterM.armour, 0) - safe_num(baseM.armour, 0)
    local lo = type(modText) == "string" and modText:lower() or ""
    local isEvMod = lo:find("evasion", 1, true) ~= nil or lo:find("deflect", 1, true) ~= nil
    if (dEv > 15 or isEvMod) and dEs <= 20 and dLife <= 15 and dAr <= 60 then
        return round_n(ehpPct * 0.15, 2)
    end
    return ehpPct
end

-- Classifies a Trade 2 stat line into a mutually exclusive PoE 2 mod bucket so
-- composite rare benchmarks never illegally stack e.g. +Spell Skills & +Projectile Skills.
local function classify_mod_bucket(text)
    local lo = type(text) == "string" and text:lower() or ""
    if lo:find("level of all", 1, true) and lo:find("skill", 1, true) then return "gem_level" end
    if lo:find("more spell damage", 1, true) then return "more_spell_dmg" end
    if lo:find("movement speed", 1, true) then return "move_speed" end
    if lo == "#% increased physical damage" or lo == "#% increased physical damage (local)" then return "local_pct_phys" end
    if lo:find("adds # to # physical damage", 1, true) then return "flat_phys" end
    if lo:find("to fire resistance", 1, true) then return "res_fire" end
    if lo:find("to cold resistance", 1, true) then return "res_cold" end
    if lo:find("to lightning resistance", 1, true) then return "res_light" end
    if lo:find("to chaos resistance", 1, true) then return "res_chaos" end
    if lo:find("to all elemental resistances", 1, true) then return "res_all" end
    if lo:find("to spirit", 1, true) then return "spirit" end
    if lo:find("to maximum life", 1, true) then return "flat_life" end
    if lo:find("to maximum energy shield", 1, true) then return "flat_es" end
    if lo:find("increased energy shield", 1, true) or lo:find("increased evasion and energy shield", 1, true) or lo:find("increased armour and energy shield", 1, true) or lo:find("increased armour, evasion and energy shield", 1, true) then
        return "pct_def"
    end
    if lo:find("increased attack speed", 1, true) then return "attack_speed" end
    if lo:find("increased cast speed", 1, true) then return "cast_speed" end
    if lo:find("critical hit chance", 1, true) then return "crit_chance" end
    if lo:find("critical", 1, true) and lo:find("bonus", 1, true) then return "crit_bonus" end
    if lo:find("to accuracy rating", 1, true) then return "accuracy" end
    if lo:find("gain deflection", 1, true) then return "deflection" end
    return nil
end

local function simulate_composite_rare_benchmark(slotName, blankRaw, results, equippedOut, equippedM, mode, wDps, wEhp, wMaxHit, useSyntheticJewel)
    if useSyntheticJewel or not results or #results == 0 or not blankRaw or not equippedOut or not equippedM then
        return nil, nil, nil
    end
    local pickedLines = {}
    local seenBuckets = {}
    local seenTexts = {}
    for _, r in ipairs(results) do
        if #pickedLines >= 4 then break end
        if r._probeLine and r._probeLine ~= "" and (r.totalGainPct or 0) > 0.2 then
            local bucket = classify_mod_bucket(r.text)
            local tKey = (r.text or ""):lower()
            if (not bucket or not seenBuckets[bucket]) and not seenTexts[tKey] then
                if bucket then seenBuckets[bucket] = true end
                seenTexts[tKey] = true
                pickedLines[#pickedLines + 1] = { line = r._probeLine, custom = true }
            end
        end
    end
    if #pickedLines == 0 then
        return nil, nil, nil
    end
    local benchItem = new("Item"):Item(blankRaw)
    if not benchItem then return nil, nil, nil end
    benchItem.explicitModLines = pickedLines
    benchItem:BuildAndParseRaw()
    local okB, benchOut = pcall(function()
        return ARC_BRIDGE.state.calcFunc({ repSlotName = slotName, repItem = benchItem }, false)
    end)
    if not okB or not benchOut then
        return nil, nil, nil
    end
    local benchM = extract_output_metrics(benchOut, ARC_BRIDGE.state.mainEnv)
    local bDps = safe_dps_pct_delta(equippedM.combinedDps, benchM.combinedDps)
    local bMax = compute_pct_delta(equippedM.worstMaxHit, benchM.worstMaxHit)
    local bEhpRaw = safe_ehp_pct_delta(equippedOut, benchOut, equippedM, benchM, bMax)
    local bEhp = damp_evasion_ehp_mirage(equippedM, equippedM, benchM, bMax, bEhpRaw, "")
    local bGoal = compute_goal_mode_bonus(mode, equippedM, equippedM, benchM, slotName, false)
    local bComp = (bDps * wDps) + (bEhp * wEhp) + (bMax * wMaxHit) + bGoal
    return round_n(math.max(0.0, bComp), 2), round_n(bDps, 2), round_n(bEhp, 2)
end

local function collect_category_mod_info(b, category, jewelBase)
    local itemBases = b and b.data and b.data.itemBases
    local itemModsRoot = b and b.data and b.data.itemMods
    local itemMods = nil
    local isItemModPool = false
    if type(itemModsRoot) == "table" then
        if category == "Jewel" or category == "BaseJewel" or category == "RadiusJewel" or category == "AnyJewel" then
            itemMods = itemModsRoot.Jewel
        elseif category == "LifeFlask" or category == "ManaFlask" or category == "Flask" then
            itemMods = itemModsRoot.Flask
        elseif category == "Charm" then
            itemMods = itemModsRoot.Charm
        else
            itemMods = itemModsRoot.Item
            isItemModPool = true
        end
    end
    if type(itemBases) ~= "table" or type(itemMods) ~= "table" then
        return nil, {}, false
    end

    local normJewelBase = normalize_jewel_base(jewelBase)
    -- Collect deduplicated natural tag sets across all non-hidden, non-Demigod bases in this category
    local tagSets = {}
    local seenSigs = {}
    local multiMap = CATEGORY_TO_BASE_TYPES[category]
    for baseId, base in pairs(itemBases) do
        if type(base) == "table" and not base.hidden
            and not (type(baseId) == "string" and baseId:find("Demigod", 1, true))
            and type(base.tags) == "table"
        then
            local matches = false
            if category == "Quarterstaff" then
                matches = (base.type == "Quarterstaff" or (base.type == "Staff" and base.subType == "Warstaff"))
            elseif category == "Staff" then
                matches = (base.type == "Staff" and base.subType ~= "Warstaff")
            elseif category == "Buckler" then
                matches = (base.type == "Buckler" or (base.type == "Shield" and (base.subType == "Evasion" or base.tags.buckler == true)))
            elseif category == "TowerShield" then
                matches = (base.type == "Tower Shield" or (base.type == "Shield" and (base.subType == "Armour" or base.tags.str_shield == true)))
            elseif category == "CrestShield" then
                matches = (base.type == "Crest Shield" or (base.type == "Shield" and (base.subType == "Armour/Energy Shield" or base.tags.str_int_shield == true)))
            elseif category == "Targe" then
                matches = (base.type == "Targe" or (base.type == "Shield" and (base.subType == "Armour/Evasion" or base.tags.str_dex_shield == true)))
            elseif category == "Shield" then
                matches = (base.tags.shield == true or base.type == "Shield" or base.type == "Tower Shield" or base.type == "Crest Shield" or base.type == "Targe" or base.type == "Buckler")
            elseif category == "BaseJewel" then
                if normJewelBase then
                    matches = (base.type == "Jewel" and base.name == normJewelBase)
                else
                    matches = (base.type == "Jewel" and not (base.subType and base.subType:match("Radius")) and base.subType ~= "Timeless")
                end
            elseif category == "RadiusJewel" then
                matches = (base.type == "Jewel" and base.subType ~= nil and base.subType:match("Radius") ~= nil)
            elseif category == "Jewel" or category == "AnyJewel" then
                if normJewelBase then
                    matches = (base.type == "Jewel" and base.name == normJewelBase)
                else
                    matches = (base.type == "Jewel")
                end
            elseif category == "LifeFlask" then
                matches = (base.type == "Flask" and (base.subType == "Life" or base.tags.life_flask == true))
            elseif category == "ManaFlask" then
                matches = (base.type == "Flask" and (base.subType == "Mana" or base.tags.mana_flask == true))
            elseif category == "Charm" then
                matches = (base.type == "Charm")
            elseif multiMap then
                matches = (multiMap[base.type] == true)
            else
                matches = (base.type == category)
            end

            if matches then
                local keys = {}
                local tset = { default = true }
                local allowedSlotTags = ALLOWED_SLOT_TAGS_FOR_CATEGORY[category]
                for tag, enabled in pairs(base.tags) do
                    local isForeignSlot = FOREIGN_SLOT_IDENTITY_TAGS[tag] == true
                        and (allowedSlotTags ~= nil and allowedSlotTags[tag] ~= true)
                    if enabled and not isForeignSlot and tag ~= "default" and tag ~= "demigods" and tag ~= "not_for_sale"
                        and not tag:match("_basetype$")
                        and not tag:match("^genesis_tree_")
                        and not tag:match("^no_.*_spell_mods$")
                    then
                        tset[tag] = true
                        keys[#keys + 1] = tag
                    end
                end
                table.sort(keys)
                local sig = table.concat(keys, ",")
                if not seenSigs[sig] then
                    seenSigs[sig] = true
                    tagSets[#tagSets + 1] = tset
                end
            end
        end
    end
    return itemMods, tagSets, isItemModPool
end

local function mod_can_spawn_for_tagsets(mod, tagSets)
    for _, tset in ipairs(tagSets) do
        for i, wkey in ipairs(mod.weightKey) do
            if tset[wkey] then
                if (mod.weightVal[i] or 0) > 0 then
                    return true
                end
                break
            end
        end
    end
    return false
end

local function extract_mod_line_range(line, hashCount, invertOnNegative, tradeText)
    if type(line) ~= "string" or line == "" then return nil, nil end
    local tokens = {}
    local pos = 1
    local len = #line
    while pos <= len do
        local rs, re, a, b2 = line:find("%((%-?%d+%.?%d*)%-(%-?%d+%.?%d*)%)", pos)
        local ns, ne, n = line:find("(%-?%d+%.?%d*)", pos)
        if rs and (not ns or rs <= ns) then
            local v1, v2 = tonumber(a), tonumber(b2)
            if v1 and v2 then
                if v1 > v2 then v1, v2 = v2, v1 end
                tokens[#tokens + 1] = { v1, v2 }
            end
            pos = re + 1
        elseif ns then
            local v = tonumber(n)
            if v then
                tokens[#tokens + 1] = { v, v }
            end
            pos = ne + 1
        else
            break
        end
    end
    if #tokens == 0 then return nil, nil end
    local lo, hi
    if hashCount == 2 and #tokens >= 2 then
        lo = (tokens[1][1] + tokens[2][1]) * 0.5
        hi = (tokens[1][2] + tokens[2][2]) * 0.5
    else
        lo = tokens[1][1]
        hi = tokens[1][2]
    end
    if invertOnNegative and type(tradeText) == "string" then
        local isOpposite = (tradeText:find("increased", 1, true) and line:find("reduced", 1, true))
            or (tradeText:find("reduced", 1, true) and line:find("increased", 1, true))
            or (tradeText:find("more", 1, true) and line:find("less", 1, true))
            or (tradeText:find("less", 1, true) and line:find("more", 1, true))
            or (tradeText:find("slower", 1, true) and line:find("faster", 1, true))
            or (tradeText:find("faster", 1, true) and line:find("slower", 1, true))
        if isOpposite then
            lo, hi = -hi, -lo
        end
    end
    return lo, hi
end

local function synthesize_natural_explicit_candidates(b, natCat, explicitTable, category, outList, seenHashes, jewelBase)
    local itemMods, tagSets, isItemModPool = collect_category_mod_info(b, natCat, jewelBase)
    if not isItemModPool or type(itemMods) ~= "table" or #tagSets == 0 then
        return
    end
    local rangesByHash = {}
    for _, mod in pairs(itemMods) do
        if type(mod) == "table"
            and (mod.type == "Prefix" or mod.type == "Suffix")
            and type(mod.tradeHashes) == "table"
            and type(mod.weightKey) == "table"
            and type(mod.weightVal) == "table"
            and mod_can_spawn_for_tagsets(mod, tagSets)
        then
            for h, rawLines in pairs(mod.tradeHashes) do
                local hs = tostring(h)
                if not seenHashes[hs] then
                    local entry = explicitTable[hs]
                    if entry and entry.tradeMod and entry.tradeMod.id and entry.tradeMod.text then
                        local _, hashCount = entry.tradeMod.text:gsub("#", "")
                        if hashCount == 1 or hashCount == 2 then
                            local lines = (type(rawLines) == "table" and #rawLines > 0) and rawLines or { mod[1] }
                            for _, ln in ipairs(lines) do
                                local lo, hi = extract_mod_line_range(ln, hashCount, entry.invertOnNegative, entry.tradeMod.text)
                                if lo ~= nil and hi ~= nil then
                                    local r = rangesByHash[hs]
                                    if not r then
                                        rangesByHash[hs] = { min = lo, max = hi }
                                    else
                                        if lo < r.min then r.min = lo end
                                        if hi > r.max then r.max = hi end
                                    end
                                end
                            end
                        end
                    end
                end
            end
        end
    end
    for hs, r in pairs(rangesByHash) do
        if r.max ~= 0 or r.min ~= 0 then
            local effRange = r
            if category == "Focus" and hs == "124131830" and effRange.max > 1 then
                effRange = { min = math.min(effRange.min, 1), max = 1 }
            end
            outList[#outList + 1] = { entry = explicitTable[hs], range = effRange, hashStr = hs }
            seenHashes[hs] = true
        end
    end
end

-- PoE 2 1.0 ModItem.lua live weightVal > 0 cross-check per equipment category (v7.0.8):
-- Prevents dead legacy weight=0 mods (e.g. % increased Spell Damage on Wand/Staff/Focus, flat ES on Ring)
-- and non-natural Bloodmarked/Desecrated/GenesisTree mods from stealing Trade 2 query slots.
local function get_natural_explicit_hashes(b, category, jewelBase)
    ARC_BRIDGE.state.naturalModHashesCache = ARC_BRIDGE.state.naturalModHashesCache or {}
    local normJb = normalize_jewel_base(jewelBase)
    local cacheKey = normJb and (tostring(category) .. ":" .. normJb) or tostring(category)
    local cached = ARC_BRIDGE.state.naturalModHashesCache[cacheKey]
    if cached then
        return cached.hashes, cached.count
    end

    local hashes = {}
    local count = 0
    local itemMods, tagSets = collect_category_mod_info(b, category, normJb)
    if type(itemMods) == "table" and #tagSets > 0 then
        for _, mod in pairs(itemMods) do
            if type(mod) == "table"
                and (mod.type == "Prefix" or mod.type == "Suffix")
                and type(mod.tradeHashes) == "table"
                and type(mod.weightKey) == "table"
                and type(mod.weightVal) == "table"
                and mod_can_spawn_for_tagsets(mod, tagSets)
            then
                for h, _ in pairs(mod.tradeHashes) do
                    local hs = tostring(h)
                    if not hashes[hs] then
                        hashes[hs] = true
                        count = count + 1
                    end
                end
            end
        end
    end

    ARC_BRIDGE.state.naturalModHashesCache[cacheKey] = { hashes = hashes, count = count }
    return hashes, count
end

-- PoB2 TradeQueryGenerator-faithful marginal stat weight engine:
-- Reuses one blank base via BuildAndParseRaw(), handles local weapon/armour mods (C1),
-- uses TradeHelpers.getTradeCategory (C3), and ports swapInverse/overrideModLine/signed weights (C4).
function ARC_BRIDGE.compute_slot_weights(req)
    local t0 = GetTime()
    req = type(req) == "table" and req or {}
    local b = __mainObject__.main.modes["BUILD"]
    if not ARC_BRIDGE.state.calcFunc or not ARC_BRIDGE.state.calcBase then
        refresh_warm_calculators()
    end

    local slotName = normalize_slot_name(req.slotName) or "Ring 1"
    local mode = (opt_str(req.mode) or "balanced"):lower()
    local maxMods = opt_num(req.maxMods) or 80
    local reqJewelBase = normalize_jewel_base(req.jewelBase)
    local slotObj = b.itemsTab.slots[slotName]
    local useSyntheticJewel = false
    -- Resolve generic "Jewel" / "Jewel 1" / "Jewel N" aliases to active PoB2 "Jewel <nodeId>" socket slots,
    -- falling back to a synthetic passive jewel node if the build has not allocated a Jewel Socket yet.
    if not slotObj and slotName:find("^Jewel") then
        local activeJewels = {}
        for sName, sObj in pairs(b.itemsTab.slots or {}) do
            if type(sName) == "string" and sName:find("^Jewel ") and type(sObj) == "table" and not sObj.inactive then
                local isShown = true
                if type(sObj.shown) == "function" then
                    local okS, sh = pcall(sObj.shown, sObj)
                    if okS and not sh then isShown = false end
                end
                if isShown then activeJewels[#activeJewels + 1] = sName end
            end
        end
        table.sort(activeJewels)
        if #activeJewels > 0 then
            local idx = tonumber(slotName:match("^Jewel%s+(%d+)$")) or 1
            if idx < 1 or idx > #activeJewels then idx = 1 end
            slotName = activeJewels[idx]
            slotObj = b.itemsTab.slots[slotName]
        else
            useSyntheticJewel = true
        end
    end
    if not slotObj and not useSyntheticJewel then
        return { error = "Unknown slot: " .. tostring(slotName) }
    end
    -- Gate #3 M2: Block inactive/hidden conditional slots (e.g. Ring 3 without Unseen Hand) BEFORE hitting Trade 2!
    if slotObj and slotObj.inactive then
        return { error = "Slot '" .. slotName .. "' is inactive for this build" }
    end
    if slotObj and not slotObj.weaponSet and type(slotObj.shown) == "function" then
        local okShown, shown = pcall(slotObj.shown, slotObj)
        if okShown and not shown then
            return { error = "Slot '" .. slotName .. "' is not unlocked for this build" }
        end
    end

    local curItem = slotObj and slotObj.selItemId and b.itemsTab.items[slotObj.selItemId] or nil
    local tradeHelpers = get_trade_helpers()
    local tradeApiCat, inferredCat
    if useSyntheticJewel then
        tradeApiCat, inferredCat = "jewel", "BaseJewel"
    else
        tradeApiCat, inferredCat = tradeHelpers.getTradeCategory(slotName, curItem)
    end

    -- Honor caller's explicit itemCategory override; for empty Weapon 1/2 infer class/skill/offhand archetype cleanly!
    local reqCat = opt_str(req.itemCategory)
    if reqCat == "Tower Shield" then reqCat = "TowerShield"
    elseif reqCat == "Crest Shield" then reqCat = "CrestShield" end
    local category = reqCat or inferredCat
    local baseSlotForCat = slotName:gsub(" Swap$", ""):gsub(" Set 3$", "")
    if baseSlotForCat == "Weapon 1" and curItem == nil and reqCat == nil then
        category, tradeApiCat = infer_default_weapon1_category(b)
    elseif baseSlotForCat == "Weapon 2" and curItem == nil and reqCat == nil then
        local wep1SlotName = slotName:gsub("^Weapon 2", "Weapon 1")
        local wep1Slot = b.itemsTab.slots[wep1SlotName]
        local wep1 = wep1Slot and wep1Slot.selItemId and b.itemsTab.items[wep1Slot.selItemId]
        local w1Type = wep1 and wep1.type or ""
        if w1Type == "Bow" then
            category = "Quiver"
            tradeApiCat = "armour.quiver"
        elseif w1Type == "Wand" or (w1Type == "Staff" and (not wep1.base or wep1.base.subType ~= "Warstaff")) then
            category = "Focus"
            tradeApiCat = "armour.focus"
        elseif w1Type == "Talisman" then
            category = "Sceptre"
            tradeApiCat = "weapon.sceptre"
        else
            category = "Shield"
            tradeApiCat = "armour.shield"
        end
    end
    if not category then
        if baseSlotForCat == "Weapon 1" then
            category, tradeApiCat = infer_default_weapon1_category(b)
        elseif baseSlotForCat == "Weapon 2" then
            category = "Shield"; tradeApiCat = "armour.shield"
        elseif slotName:find("^Charm") then
            category = "Charm"; tradeApiCat = "flask"
        else
            return { error = "Unsupported slot for Trade 2 weights: " .. tostring(slotName) }
        end
    end

    local isJewelSlotOrCat = (category == "Jewel" or category == "BaseJewel" or slotName:find("^Jewel") ~= nil)
    local baseName = (isJewelSlotOrCat and reqJewelBase) or resolve_blank_base(b, category, (reqCat == nil) and curItem or nil)
    if not baseName then
        return { error = "No valid PoE 2 base item found for category '" .. tostring(category) .. "'" }
    end

    local blankRaw = "Rarity: RARE\nOmen Probe\n" .. baseName .. "\n"
    local blankItem = new("Item"):Item(blankRaw)
    if not blankItem or not blankItem.base then
        return { error = "Failed to construct probe base item '" .. tostring(baseName) .. "'" }
    end
    -- Re-derive tradeApiCat from blankItem when caller explicitly overrode itemCategory (L2)
    if reqCat then
        local overrideApiCat = tradeHelpers.getTradeCategory(slotName, blankItem)
        if overrideApiCat then tradeApiCat = overrideApiCat end
    end
    -- Workaround upstream PoB2 v0.28.0 TradeHelpers.lua:324-326 bug
    -- (maps Targe -> armour.focus and TowerShield/CrestShield -> armour.towershield/armour.crestshield).
    tradeApiCat = normalize_trade_api_category(category, tradeApiCat)

    -- Verify the probe item is actually equippable in this slot (e.g., Shield on Weapon 2 fails if 2H Crossbow is in Weapon 1!)
    if not useSyntheticJewel and not b.itemsTab:IsItemValidForSlot(blankItem, slotName) then
        return { error = "Slot '" .. slotName .. "' is blocked by currently equipped Weapon 1" }
    end

    local equippedOut = ARC_BRIDGE.state.calcBase
    local unequippedOut = equippedOut
    if curItem ~= nil and not useSyntheticJewel then
        local okU, uOut = pcall(function()
            return ARC_BRIDGE.state.calcFunc({ repSlotName = slotName, repItem = nil }, false)
        end)
        if okU and uOut then
            unequippedOut = uOut
        end
    end
    local slotFreeStr = math.floor(safe_num(unequippedOut and unequippedOut.Str, 0))
    local slotFreeDex = math.floor(safe_num(unequippedOut and unequippedOut.Dex, 0))
    local slotFreeInt = math.floor(safe_num(unequippedOut and unequippedOut.Int, 0))

    local baseOut = useSyntheticJewel and equippedOut or ARC_BRIDGE.state.calcFunc({ repSlotName = slotName, repItem = blankItem }, false)
    local baseM = extract_output_metrics(baseOut, ARC_BRIDGE.state.mainEnv)
    local equippedM = extract_output_metrics(equippedOut, ARC_BRIDGE.state.mainEnv)

    local wDps, wEhp, wMaxHit
    if mode == "balanced" then
        wDps, wEhp, wMaxHit = 1.0, 0.85, 0.55
    else
        wDps, wEhp, wMaxHit = mode_weights_lua(mode)
    end

    local qMods = load_query_mods()
    local explicitTable = qMods and qMods["Explicit"] or {}
    -- Map Trade categories that use different QueryMods keys (Jewel -> RadiusJewel/BaseJewel/AnyJewel)
    local queryCategory = category
    if category == "Jewel" then
        if reqJewelBase then
            queryCategory = "BaseJewel"
        else
            local jewelSub = (curItem and curItem.base and curItem.base.subType)
                or (blankItem and blankItem.base and blankItem.base.subType)
                or ""
            queryCategory = jewelSub:match("Radius") and "RadiusJewel" or "BaseJewel"
        end
    end
    local isBaseJewelPool = (queryCategory == "BaseJewel") or (category == "BaseJewel")

    local function collect_explicit_candidates(qCat, natCat, jbFilter)
        local natHashes, natCount = get_natural_explicit_hashes(b, natCat, jbFilter)
        local useNat = (natCount >= 5)
        local outList = {}
        local seenHashes = {}
        local fallbackShield = (qCat == "Buckler" or qCat == "TowerShield" or qCat == "CrestShield" or qCat == "Targe")
        for hashKey, entry in pairs(explicitTable) do
            local range = entry[qCat] or (fallbackShield and entry["Shield"] or nil)
            if range and entry.tradeMod and entry.tradeMod.id and entry.tradeMod.text then
                local hashStr = tostring(hashKey)
                local allowed = (not useNat) or (natHashes[hashStr] == true)
                if allowed then
                    local _, hashCount = entry.tradeMod.text:gsub("#", "")
                    if (hashCount == 1 or hashCount == 2) and range.max ~= nil and range.min ~= nil and (range.max ~= 0 or range.min ~= 0) then
                        local effRange = range
                        -- PoE 2 1.0: Natural Focus +Spell Skills caps at +1 (GlobalSpellGemsLevelFociPrefix1, ilvl 33); +2 is Essence-only ilvl 72+.
                        if category == "Focus" and hashStr == "124131830" and effRange.max > 1 then
                            effRange = { min = math.min(effRange.min, 1), max = 1 }
                        end
                        outList[#outList + 1] = { entry = entry, range = effRange, hashStr = hashStr }
                        seenHashes[hashStr] = true
                    end
                end
            end
        end
        -- Workaround upstream PoB2 v0.28.0 PR #2844 QueryMods.lua["Explicit"] gap
        -- (0 entries for Shield/TowerShield/CrestShield/Targe/Buckler, 13 Essence-only entries for Quarterstaff).
        if #outList < 15 and natCount > 0 then
            synthesize_natural_explicit_candidates(b, natCat, explicitTable, category, outList, seenHashes, jbFilter)
        end
        return outList
    end

    local function sort_candidates_by_priority(list)
        table.sort(list, function(a, b2)
            local pa, pb = mod_priority_score(a.entry.tradeMod.text, mode), mod_priority_score(b2.entry.tradeMod.text, mode)
            if pa ~= pb then return pa > pb end
            return a.entry.tradeMod.id < b2.entry.tradeMod.id
        end)
    end

    -- v7.0.8 + v8.7.0: Cross-check explicit QueryMods against live Data/Mod*.lua natural weightVal > 0 rolls,
    -- and enforce strict per-Jewel-base legal pools (Ruby / Emerald / Sapphire) so Trade 2 never mixes pools!
    local naturalCat = (category == "Jewel") and queryCategory or category
    local recommendedJewelBase = nil
    local jewelBaseHashSets = nil
    local candidates
    if isBaseJewelPool and reqJewelBase then
        recommendedJewelBase = reqJewelBase
        candidates = collect_explicit_candidates("BaseJewel", "BaseJewel", reqJewelBase)
        sort_candidates_by_priority(candidates)
    elseif isBaseJewelPool then
        -- Probe all 3 legal Jewel bases with round-robin interleaved priority so each base gets fair coverage
        local JEWEL_BASES = { "Ruby", "Emerald", "Sapphire" }
        jewelBaseHashSets = {}
        local perBaseLists = {}
        for _, jb in ipairs(JEWEL_BASES) do
            local hSet = get_natural_explicit_hashes(b, "BaseJewel", jb)
            jewelBaseHashSets[jb] = hSet
            local lst = collect_explicit_candidates("BaseJewel", "BaseJewel", jb)
            sort_candidates_by_priority(lst)
            perBaseLists[#perBaseLists + 1] = lst
        end
        candidates = {}
        local seenInter = {}
        local idx = 1
        local addedAny = true
        while addedAny do
            addedAny = false
            for _, lst in ipairs(perBaseLists) do
                local cand = lst[idx]
                if cand then
                    addedAny = true
                    if not seenInter[cand.hashStr] then
                        seenInter[cand.hashStr] = true
                        candidates[#candidates + 1] = cand
                    end
                end
            end
            idx = idx + 1
        end
    else
        candidates = collect_explicit_candidates(queryCategory, naturalCat, nil)
        if #candidates == 0 and category == "Jewel" and queryCategory ~= "AnyJewel" then
            candidates = collect_explicit_candidates("AnyJewel", "AnyJewel", nil)
        end
        sort_candidates_by_priority(candidates)
    end

    -- Reuse a single mutable testItem (matches TradeQueryGenerator.lua:736-737, minimizing GC churn)
    local testItem = new("Item"):Item(blankRaw)
    local results = {}
    local tested = 0

    for _, c in ipairs(candidates) do
        if tested >= maxMods then break end
        local entry = c.entry
        local range = c.range
        local tradeModValue = math.ceil((range.max - range.min) * 0.5 + range.min)
        if tradeModValue == 0 then
            tradeModValue = (range.max ~= 0) and range.max or range.min
        end
        if tradeModValue ~= 0 then
            local modValue = tradeModValue
            local sc = entry.specialCaseData or {}
            local modLine
            if (modValue == 1 or modValue == -1) and sc.overrideModLineSingular ~= nil then
                modLine = sc.overrideModLineSingular
            elseif (modValue ~= 1 and modValue ~= -1) and sc.overrideModLinePlural ~= nil then
                modLine = sc.overrideModLinePlural
            elseif sc.overrideModLine ~= nil then
                modLine = sc.overrideModLine
            else
                modLine = entry.tradeMod.text
            end

            if entry.invertOnNegative and modValue < 0 then
                modLine = swap_inverse(modLine)
                modValue = -1 * modValue
            end

            if modLine:find("+#", 1, true) and modValue >= 0 then
                modLine = modLine:gsub("#", tostring(modValue))
            elseif entry.usePositiveSign and modValue >= 0 then
                modLine = modLine:gsub("#", "+" .. tostring(modValue))
            else
                modLine = modLine:gsub("%+?#", tostring(modValue))
            end
            modLine = modLine:gsub("%(Local%)", "")

            testItem.explicitModLines = { { line = modLine, custom = true } }
            testItem:BuildAndParseRaw()

            -- Check the parsed line itself (works for BOTH global mods AND local weapon/armour mods!)
            local parsedLine = testItem.explicitModLines and testItem.explicitModLines[1]
            local lineParsed = parsedLine and parsedLine.modList and #parsedLine.modList > 0
            if lineParsed then
                tested = tested + 1
                local okCalc, out = pcall(function()
                    if useSyntheticJewel then
                        local mList = (testItem.modList and #testItem.modList > 0) and testItem.modList or parsedLine.modList
                        local synNode = { id = 9999999, type = "Normal", allocMode = 0, modList = mList or {} }
                        return ARC_BRIDGE.state.calcFunc({ addNodes = { [synNode] = true } }, false)
                    end
                    return ARC_BRIDGE.state.calcFunc({ repSlotName = slotName, repItem = testItem }, false)
                end)
                if okCalc and out then
                    local m = extract_output_metrics(out, ARC_BRIDGE.state.mainEnv)
                    local dpsPct = safe_dps_pct_delta(baseM.combinedDps, m.combinedDps)
                    local maxPct = compute_pct_delta(baseM.worstMaxHit, m.worstMaxHit)
                    local ehpPctRaw = safe_ehp_pct_delta(baseOut, out, baseM, m, maxPct)
                    local ehpPct = damp_evasion_ehp_mirage(equippedM, baseM, m, maxPct, ehpPctRaw, entry.tradeMod.text)
                    local goalBonus = compute_goal_mode_bonus(mode, equippedM, baseM, m, slotName, true)
                    local gain = (dpsPct * wDps) + (ehpPct * wEhp) + (maxPct * wMaxHit) + goalBonus
                    if gain > 0.05 then
                        -- Signed division preserves negative weights for negative-is-better Trade 2 stats!
                        local perUnit = gain / tradeModValue
                        results[#results + 1] = {
                            statId = entry.tradeMod.id,
                            text = entry.tradeMod.text,
                            testVal = tradeModValue,
                            totalGainPct = round_n(gain, 2),
                            weightPerPoint = round_n(perUnit * 10.0, 4),
                            dpsPct = dpsPct,
                            ehpPct = ehpPct,
                            worstMaxHitPct = maxPct,
                            _hashStr = c.hashStr,
                            _probeLine = modLine,
                        }
                    end
                end
            end
        end
    end

    table.sort(results, function(a, b2) return a.totalGainPct > b2.totalGainPct end)

    -- If jewelBase was omitted on a BaseJewel slot, pick the highest-scoring legal base (top-4 mods)
    -- and emit ONLY that base's legal mods so Trade 2 never mixes Ruby + Emerald + Sapphire!
    if isBaseJewelPool and not reqJewelBase and jewelBaseHashSets then
        local attrAffinity = {
            Ruby = safe_num(equippedM.str, 0),
            Emerald = safe_num(equippedM.dex, 0),
            Sapphire = safe_num(equippedM.intel, 0),
        }
        local bestBase = "Ruby"
        local bestScore = -1.0
        local bestCount = -1
        for _, jb in ipairs({ "Ruby", "Emerald", "Sapphire" }) do
            local hSet = jewelBaseHashSets[jb] or {}
            local topSum = 0.0
            local cnt = 0
            for _, r in ipairs(results) do
                if r._hashStr and hSet[r._hashStr] then
                    cnt = cnt + 1
                    if cnt <= 4 then
                        topSum = topSum + r.totalGainPct
                    end
                end
            end
            local better = (topSum > bestScore + 0.01)
                or (math.abs(topSum - bestScore) <= 0.01 and cnt > bestCount)
                or (math.abs(topSum - bestScore) <= 0.01 and cnt == bestCount and (attrAffinity[jb] or 0) > (attrAffinity[bestBase] or 0))
            if better then
                bestBase = jb
                bestScore = topSum
                bestCount = cnt
            end
        end
        recommendedJewelBase = bestBase
        local winSet = jewelBaseHashSets[bestBase] or {}
        local filtered = {}
        for _, r in ipairs(results) do
            if r._hashStr and winSet[r._hashStr] then
                r._hashStr = nil
                filtered[#filtered + 1] = r
            end
        end
        results = filtered
    else
        for _, r in ipairs(results) do
            r._hashStr = nil
        end
    end

    local benchUpgradePct, benchDpsPct, benchEhpPct = simulate_composite_rare_benchmark(
        slotName, blankRaw, results, equippedOut, equippedM, mode, wDps, wEhp, wMaxHit, useSyntheticJewel
    )
    for _, r in ipairs(results) do
        r._probeLine = nil
    end

    local curDpsLoss = safe_dps_pct_delta(equippedM.combinedDps, baseM.combinedDps)
    local curMaxLoss = compute_pct_delta(equippedM.worstMaxHit, baseM.worstMaxHit)
    local curEhpLoss = safe_ehp_pct_delta(equippedOut, baseOut, equippedM, baseM, curMaxLoss)
    -- Symmetric denominator (% gain of currently equipped item over blank base) for fair Slot Priority headroom (C1!)
    local eqOverBlankDps = compute_pct_delta(baseM.combinedDps, equippedM.combinedDps)
    local eqOverBlankMax = compute_pct_delta(baseM.worstMaxHit, equippedM.worstMaxHit)
    local eqOverBlankEhp = safe_ehp_pct_delta(baseOut, equippedOut, baseM, equippedM, eqOverBlankMax)

    collectgarbage("step", 200)
    return {
        slotName = slotName,
        itemCategory = category,
        tradeApiCategory = tradeApiCat or "",
        mode = mode,
        testedMods = tested,
        equippedName = curItem and (curItem.name or curItem.title or curItem.baseName) or "(Empty)",
        equippedRarity = curItem and opt_str(curItem.rarity) or nil,
        blankDeltaDpsPct = curDpsLoss,
        blankDeltaEhpPct = curEhpLoss,
        equippedOverBlankDpsPct = eqOverBlankDps,
        equippedOverBlankEhpPct = eqOverBlankEhp,
        equippedOverBlankMaxHitPct = eqOverBlankMax,
        benchmarkUpgradePct = benchUpgradePct,
        benchmarkDpsPct = benchDpsPct,
        benchmarkEhpPct = benchEhpPct,
        slotFreeStr = slotFreeStr,
        slotFreeDex = slotFreeDex,
        slotFreeInt = slotFreeInt,
        recommendedJewelBase = recommendedJewelBase,
        weights = results,
        calcMs = safe_u32(GetTime() - t0),
    }
end

-- Simulates real PoE 2 uniques from PoB2's main.uniqueDB (507 items!) against the live character,
-- strictly enforcing IsItemValidForSlot, Staff/Warstaff subtype matching, limit == 1 rings, and pcall isolation.
function ARC_BRIDGE.simulate_uniques(req)
    local t0 = GetTime()
    req = type(req) == "table" and req or {}
    local b = __mainObject__.main.modes["BUILD"]
    if not ARC_BRIDGE.state.calcFunc or not ARC_BRIDGE.state.calcBase then
        refresh_warm_calculators()
    end

    local slotFilter = normalize_slot_name(req.slotName)
    local mode = (opt_str(req.mode) or "balanced"):lower()
    local wDps, wEhp, wMaxHit = mode_weights_lua(mode)
    local maxLevel = opt_num(req.maxLevel) or (b.characterLevel or 100)
    local limit = opt_num(req.limit) or 25
    local udb = __mainObject__.main.uniqueDB
    if not udb or not udb.list then
        return { error = "PoB2 uniqueDB not loaded" }
    end

    local baseOut = ARC_BRIDGE.state.calcBase
    local baseM = extract_output_metrics(baseOut, ARC_BRIDGE.state.mainEnv)
    local bossBaseDps = ARC_BRIDGE.state.bossBaseEval and ARC_BRIDGE.state.bossBaseEval.dps or nil
    local bossIdx = ARC_BRIDGE.state.bossSkillIndex

    -- Precompute currently equipped unique titles for limit == 1 fallback & same-slot skip
    local equippedTitlesBySlot = {}
    local equippedTitlesAll = {}
    for sName, slot in pairs(b.itemsTab.slots or {}) do
        local it = slot.selItemId and b.itemsTab.items[slot.selItemId]
        if it and it.title then
            equippedTitlesBySlot[sName] = it.title
            equippedTitlesAll[it.title] = (equippedTitlesAll[it.title] or 0) + 1
        end
    end

    local uniqueList = {}
    for name, item in pairs(udb.list) do
        if item and item.base and not item.base.hidden then
            -- Skip Flasks & Charms during unfiltered gear scans unless caller explicitly requests them
            local isFlaskOrCharm = (item.type == "Flask" or item.type == "Charm")
            if not isFlaskOrCharm or (slotFilter and (slotFilter:find("^Flask") or slotFilter:find("^Charm"))) then
                local reqLvl = safe_u32(item.requirements and item.requirements.level)
                if reqLvl <= maxLevel then
                    local candSlots = get_valid_candidate_slots(b, item, slotFilter)
                    if #candSlots > 0 then
                        -- Match weapon type & Staff/Warstaff subtype per candidate main-hand slot (Set I/II/III)
                        local filteredSlots = {}
                        for _, sName in ipairs(candSlots) do
                            local keepSlot = true
                            if type(sName) == "string" and sName:match("^Weapon 1") then
                                local w1Slot = b.itemsTab.slots[sName]
                                local curSlotWep = w1Slot and w1Slot.selItemId and b.itemsTab.items[w1Slot.selItemId]
                                if curSlotWep and curSlotWep.base then
                                    if item.type ~= curSlotWep.type then
                                        keepSlot = false
                                    elseif item.type == "Staff" and (item.base.subType or "") ~= (curSlotWep.base.subType or "") then
                                        keepSlot = false
                                    end
                                end
                            end
                            if keepSlot then
                                filteredSlots[#filteredSlots + 1] = sName
                            end
                        end
                        if #filteredSlots > 0 then
                            uniqueList[#uniqueList + 1] = { name = name, item = item, slots = filteredSlots, reqLvl = reqLvl }
                        end
                    end
                end
            end
        end
    end
    table.sort(uniqueList, function(a, b2) return a.name < b2.name end)

    local limitCheckFn = check_item_limit_blocker or B.check_item_limit_blocker
    local baseLifeUnres = safe_num(baseOut and baseOut.LifeUnreserved, baseM.life)

    local ranked = {}
    for _, u in ipairs(uniqueList) do
        local bestScore, bestEntry = -1e9, nil
        for _, sName in ipairs(u.slots) do
            local title = u.item.title or u.name
            local alreadyInThisSlot = (equippedTitlesBySlot[sName] == title)
            local limitBlockerSlot = limitCheckFn and limitCheckFn(b, u.item, sName) or nil
            local limitBlocked = (limitBlockerSlot ~= nil)
                or ((u.item.limit == 1) and (equippedTitlesAll[title] ~= nil) and (not alreadyInThisSlot))
            if not alreadyInThisSlot and not limitBlocked then
                local okCalc, newOut = pcall(function()
                    return ARC_BRIDGE.state.calcFunc({ repSlotName = sName, repItem = u.item }, false)
                end)
                if okCalc and newOut then
                    local nm = extract_output_metrics(newOut, ARC_BRIDGE.state.mainEnv)
                    local dpsPct = safe_dps_pct_delta(baseM.combinedDps, nm.combinedDps)
                    local worstPct = compute_pct_delta(baseM.worstMaxHit, nm.worstMaxHit)
                    local ehpPct, effEhpFallbackPct = safe_ehp_pct_delta(baseOut, newOut, baseM, nm, worstPct)
                    local bossPct = nil
                    if bossBaseDps and bossBaseDps > 0.001 and bossIdx then
                        local bossRepSlot, shouldEvalBoss = resolve_boss_rep_slot(b, sName, bossIdx)
                        if shouldEvalBoss and bossRepSlot then
                            local bEval = eval_boss_skill(b, { repSlotName = bossRepSlot, repItem = u.item })
                            if bEval then
                                bossPct = compute_pct_delta(bossBaseDps, bEval.dps)
                            end
                        end
                    end

                    local hasAttrBlocker = check_advisor_attr_blocker(b, baseOut, newOut, baseM, nm, u.item, sName)
                    local hasSpiritBlocker = (nm.spiritUnreserved < 0 and nm.spiritUnreserved < baseM.spiritUnreserved)
                        or ((nm.spiritUnreservedStrict or 0) < 0 and (nm.spiritUnreservedStrict or 0) < (baseM.spiritUnreservedStrict or 0))
                    local disablesMainSkill = (baseM.combinedDps > 0.001 and nm.combinedDps <= 0.001)
                    local unreservedLifeZero = (newOut.LifeUnreserved ~= nil
                        and safe_num(newOut.LifeUnreserved, nm.life) <= 0
                        and baseLifeUnres > 0)
                    local breaksResistCap = check_advisor_res_cap_break(baseM, nm, baseOut, newOut)

                    local uType = u.item.type or (u.item.base and u.item.base.type) or ""
                    local isDefOff = (is_shield_type(uType, u.item.base) or uType == "Focus" or uType == "Sceptre")
                    local baseSlot = (sName or ""):gsub(" Swap$", ""):gsub(" Set 3$", "")
                    local isWepSlot = (baseSlot == "Weapon 1" or baseSlot == "Weapon 2") and (not isDefOff)
                    local msDeltaPct = round_n(nm.moveSpeedPct - baseM.moveSpeedPct, 1)
                    local verdict, score = grade_delta(dpsPct, bossPct, ehpPct, worstPct, sName, {
                        isDefensiveOffhand = isDefOff,
                        isBoots = (sName == "Boots"),
                        moveSpeedDeltaPct = msDeltaPct,
                        effEhpFallbackPct = effEhpFallbackPct,
                        hasAttrBlocker = hasAttrBlocker,
                        hasSpiritBlocker = hasSpiritBlocker,
                        disablesMainSkill = disablesMainSkill,
                        unreservedLifeZero = unreservedLifeZero,
                        breaksResistCap = breaksResistCap,
                    })
                    if verdict ~= "BLOCKED" and verdict ~= "UNUSABLE" and mode ~= "balanced" then
                        local effDps = bossPct and ((dpsPct * 0.65) + (bossPct * 0.35)) or dpsPct
                        local effEhp = (effEhpFallbackPct ~= nil) and effEhpFallbackPct or ehpPct
                        local goalBonus = compute_goal_mode_bonus(mode, baseM, baseM, nm, sName, false)
                        local modeSc = (effDps * wDps) + (effEhp * wEhp) + (worstPct * wMaxHit) + goalBonus
                        if sName == "Boots" and msDeltaPct ~= 0 then
                            modeSc = modeSc + (msDeltaPct * 0.4)
                        end
                        if breaksResistCap then
                            modeSc = modeSc - 15.0
                        end
                        if worstPct <= -12.0 then
                            modeSc = modeSc - math.min(25.0, math.abs(worstPct) * 0.5)
                        end
                        if sName == "Boots" and msDeltaPct <= -10.0 then
                            modeSc = math.min(0.0, modeSc)
                        end
                        if isWepSlot and effDps <= -1.5 and verdict == "DOWNGRADE" then
                            modeSc = math.min(0.0, modeSc)
                        end
                        score = round_n(modeSc, 2)
                    end
                    if verdict ~= "BLOCKED" and verdict ~= "UNUSABLE" and score > bestScore then
                        bestScore = score
                        bestEntry = {
                            name = title,
                            baseName = u.item.baseName or "",
                            slotName = sName,
                            reqLevel = u.reqLvl,
                            verdict = verdict,
                            compositeScore = score,
                            clearDpsPct = dpsPct,
                            bossDpsPct = bossPct,
                            ehpPct = ehpPct,
                            worstMaxHitPct = worstPct,
                            coldResDelta = nm.coldRes - baseM.coldRes,
                            fireResDelta = nm.fireRes - baseM.fireRes,
                            lightResDelta = nm.lightRes - baseM.lightRes,
                            chaosResDelta = nm.chaosRes - baseM.chaosRes,
                            lifeDelta = nm.life - baseM.life,
                            moveSpeedDeltaPct = msDeltaPct,
                        }
                    end
                end
            end
        end

        if bestEntry and bestEntry.compositeScore > 0.5 then
            ranked[#ranked + 1] = bestEntry
        end
    end

    table.sort(ranked, function(a, b2) return a.compositeScore > b2.compositeScore end)
    local top = {}
    for i = 1, math.min(#ranked, limit) do
        top[i] = ranked[i]
    end

    collectgarbage("step", 200)
    return {
        evaluatedCount = #uniqueList,
        upgradeCount = #ranked,
        recommendations = top,
        calcMs = safe_u32(GetTime() - t0),
    }
end

-- =========================================================================
-- v5.1: RUNE & SOUL CORE ADVISOR, AMULET ANOINT RANKER & NODE POWER
-- =========================================================================

function ARC_BRIDGE.recommend_runes(req)
    local t0 = GetTime()
    req = type(req) == "table" and req or {}
    local b = __mainObject__.main.modes["BUILD"]
    if not ARC_BRIDGE.state.calcFunc or not ARC_BRIDGE.state.calcBase then
        refresh_warm_calculators()
    end

    local mode = (opt_str(req.mode) or "balanced"):lower()
    local wDps, wEhp, wMaxHit = mode_weights_lua(mode)
    local slotFilter = normalize_slot_name(req.slotName)
    local limit = opt_num(req.limit) or 20
    local charLvl = safe_u32(b.characterLevel or 1)

    local baseOut = ARC_BRIDGE.state.calcBase
    local baseM = extract_output_metrics(baseOut, ARC_BRIDGE.state.mainEnv)
    local baseLifeUnres = safe_num(baseOut and baseOut.LifeUnreserved, baseM.life)
    local bossBaseDps = ARC_BRIDGE.state.bossBaseEval and ARC_BRIDGE.state.bossBaseEval.dps or nil
    local bossIdx = ARC_BRIDGE.state.bossSkillIndex

    local socketableSlots = slotFilter and { slotFilter } or {
        "Weapon 1", "Weapon 2", "Helmet", "Body Armour", "Gloves", "Boots", "Belt"
    }

    local allRecs = {}
    local evaluated = 0

    for _, sName in ipairs(socketableSlots) do
        local slotObj = b.itemsTab.slots[sName]
        local eqItem = slotObj and slotObj.selItemId and b.itemsTab.items[slotObj.selItemId]
        if eqItem and eqItem.base and eqItem.raw then
            local maxNat = max_natural_sockets(b, eqItem)
            local eqSockets = safe_u32(eqItem.itemSocketCount)
            if (maxNat > 0 or eqSockets > 0) and not eqItem.mirrored and (eqSockets > 0 or (not eqItem.corrupted and not eqItem.sanctified)) then
                local existingRunes = {}
                -- C5 fix: seed character-wide limit counts across all OTHER slots + this item's existing runes!
                local charLimitCounts = collect_equipped_augment_limits(b, sName)
                for i = 1, eqSockets do
                    local rn = eqItem.runes and eqItem.runes[i]
                    if type(rn) == "string" and rn ~= "" and rn ~= "None" then
                        existingRunes[#existingRunes + 1] = rn
                        local lkey = rune_limit_key(b, eqItem, rn)
                        charLimitCounts[lkey] = (charLimitCounts[lkey] or 0) + 1
                    end
                end
                local filled = #existingRunes
                -- M4 fix: never wipe uninferred existing (rune) lines when Item.lua couldn't reverse-map them!
                local hasUninferredRunes = (filled == 0 and #(eqItem.runeModLines or {}) > 0)
                if not hasUninferredRunes then
                    local isEmptySocket = (filled < eqSockets)
                    local needsArtificer = (not isEmptySocket) and (not eqItem.corrupted) and (not eqItem.sanctified) and (not eqItem.mirrored) and (eqSockets < maxNat)
                    local replaceTargets = {}

                    if isEmptySocket then
                        replaceTargets[#replaceTargets + 1] = { targetSockets = eqSockets, targetIdx = filled + 1, replacesRune = nil }
                    elseif needsArtificer then
                        replaceTargets[#replaceTargets + 1] = { targetSockets = eqSockets + 1, targetIdx = eqSockets + 1, replacesRune = nil }
                    elseif eqSockets > 0 then
                        -- M4 + L3 fix: test each distinct non-socketBound rune currently in this item!
                        local seenRep = {}
                        for idx = 1, filled do
                            local rn = existingRunes[idx]
                            if not seenRep[rn] then
                                seenRep[rn] = true
                                local okBnd, isBound = pcall(function() return b.itemsTab:IsSocketBoundRune(eqItem, rn) end)
                                if not (okBnd and isBound) then
                                    replaceTargets[#replaceTargets + 1] = { targetSockets = eqSockets, targetIdx = idx, replacesRune = rn }
                                end
                            end
                        end
                    end

                    local eqUsesSoulCore = item_uses_soul_core(b, eqItem)
                    local applicable = list_applicable_runes(b, eqItem, charLvl, false, eqUsesSoulCore)
                    local okClone, simItem = pcall(function() return new("Item"):Item(eqItem.raw) end)
                    if okClone and simItem and simItem.base and #applicable > 0 and #replaceTargets > 0 then
                        local slotBest = {}
                        for _, rt in ipairs(replaceTargets) do
                            simItem.itemSocketCount = rt.targetSockets
                            local repLimitKey = rt.replacesRune and rune_limit_key(b, eqItem, rt.replacesRune) or nil
                            for _, r in ipairs(applicable) do
                                local effectiveCount = (charLimitCounts[r.limitKey] or 0) - ((repLimitKey == r.limitKey) and 1 or 0)
                                local skipSame = (rt.replacesRune == r.name)
                                if not skipSame and (r.limit <= 0 or effectiveCount < r.limit) then
                                    local simRunes = {}
                                    for i = 1, rt.targetSockets do
                                        simRunes[i] = (i <= #existingRunes) and existingRunes[i] or "None"
                                    end
                                    simRunes[rt.targetIdx] = r.name
                                    simItem.runes = simRunes
                                    local okU = pcall(function()
                                        simItem:UpdateRunes()
                                        simItem:BuildModList()
                                    end)
                                    if okU then
                                        evaluated = evaluated + 1
                                        local okC, out = pcall(function()
                                            return ARC_BRIDGE.state.calcFunc({ repSlotName = sName, repItem = simItem }, false)
                                        end)
                                        if okC and out then
                                            local nm = extract_output_metrics(out, ARC_BRIDGE.state.mainEnv)
                                            local hasAttrBlk = check_advisor_attr_blocker(b, baseOut, out, baseM, nm)
                                            local hasSpiritBlk = (nm.spiritUnreserved < 0 and nm.spiritUnreserved < baseM.spiritUnreserved)
                                                or ((nm.spiritUnreservedStrict or 0) < 0 and (nm.spiritUnreservedStrict or 0) < (baseM.spiritUnreservedStrict or 0))
                                            local disablesMain = (baseM.combinedDps > 0.001 and nm.combinedDps <= 0.001)
                                            local lifeZero = (out.LifeUnreserved ~= nil and safe_num(out.LifeUnreserved, nm.life) <= 0 and baseLifeUnres > 0)
                                            local breaksCap = check_advisor_res_cap_break(baseM, nm, baseOut, out)
                                            if not (hasAttrBlk or hasSpiritBlk or disablesMain or lifeZero or breaksCap) then
                                                local dPct = safe_dps_pct_delta(baseM.combinedDps, nm.combinedDps)
                                                local wDelta = nm.worstMaxHit - baseM.worstMaxHit
                                                local wPct = compute_pct_delta(baseM.worstMaxHit, nm.worstMaxHit)
                                                local ePct = safe_ehp_pct_delta(baseOut, out, baseM, nm, wPct)
                                                local sc = (dPct * wDps) + (ePct * wEhp) + (wPct * wMaxHit)
                                                if sc > 0.25 then
                                                    slotBest[#slotBest + 1] = {
                                                        slotName = sName,
                                                        equippedName = eqItem.name or eqItem.title or eqItem.baseName or "",
                                                        runeName = r.name,
                                                        augmentType = r.augmentType,
                                                        levelReq = r.levelReq,
                                                        modSummary = r.modSummary,
                                                        isEmptySocket = isEmptySocket,
                                                        needsArtificerOrb = needsArtificer,
                                                        replacesRune = rt.replacesRune,
                                                        clearDpsPct = dPct,
                                                        bossDpsPct = nil,
                                                        ehpPct = ePct,
                                                        worstMaxHitDelta = wDelta,
                                                        compositeScore = round_n(sc, 2),
                                                        _simRunes = simRunes,
                                                        _targetSockets = rt.targetSockets,
                                                    }
                                                end
                                            end
                                        end
                                    end
                                end
                            end
                        end
                        table.sort(slotBest, function(a, b2) return a.compositeScore > b2.compositeScore end)
                        local seenBestRune = {}
                        local taken = 0
                        for _, rec in ipairs(slotBest) do
                            if not seenBestRune[rec.runeName] then
                                seenBestRune[rec.runeName] = true
                                taken = taken + 1
                                if bossBaseDps and bossBaseDps > 0.001 and bossIdx then
                                    local bossRepSlot, shouldEvalBoss = resolve_boss_rep_slot(b, sName, bossIdx)
                                    if shouldEvalBoss and bossRepSlot then
                                        simItem.itemSocketCount = rec._targetSockets
                                        simItem.runes = rec._simRunes
                                        pcall(function()
                                            simItem:UpdateRunes()
                                            simItem:BuildModList()
                                            local bEval = eval_boss_skill(b, { repSlotName = bossRepSlot, repItem = simItem })
                                            if bEval then
                                                rec.bossDpsPct = compute_pct_delta(bossBaseDps, bEval.dps)
                                            end
                                        end)
                                    end
                                end
                                rec._simRunes = nil
                                rec._targetSockets = nil
                                allRecs[#allRecs + 1] = rec
                                if taken >= 3 then break end
                            end
                        end
                    end
                end
            end
        end
    end

    table.sort(allRecs, function(a, b2) return a.compositeScore > b2.compositeScore end)
    local top = {}
    for i = 1, math.min(#allRecs, limit) do
        top[i] = allRecs[i]
    end
    collectgarbage("step", 200)
    return {
        mode = mode,
        evaluatedCount = evaluated,
        recommendations = top,
        calcMs = safe_u32(GetTime() - t0),
    }
end

function ARC_BRIDGE.rank_anoints(req)
    local t0 = GetTime()
    req = type(req) == "table" and req or {}
    local b = __mainObject__.main.modes["BUILD"]
    if not ARC_BRIDGE.state.calcFunc or not ARC_BRIDGE.state.calcBase then
        refresh_warm_calculators()
    end

    local mode = (opt_str(req.mode) or "balanced"):lower()
    local wDps, wEhp, wMaxHit = mode_weights_lua(mode)
    local limit = opt_num(req.limit) or 20

    local baseOut = ARC_BRIDGE.state.calcBase
    local baseM = extract_output_metrics(baseOut, ARC_BRIDGE.state.mainEnv)
    local bossBaseDps = ARC_BRIDGE.state.bossBaseEval and ARC_BRIDGE.state.bossBaseEval.dps or nil
    local bossIdx = ARC_BRIDGE.state.bossSkillIndex
    local clearSkillName = get_active_skill_name(b, ARC_BRIDGE.state.clearSkillIndex)
    local manaStarved = (safe_num(baseM.manaCostPerSec, 0) > 0)
        and (safe_num(baseM.manaCostPerSec, 0) > safe_num(baseM.bossManaRecovery, 0))
    local granted = (b.calcsTab and b.calcsTab.mainEnv and b.calcsTab.mainEnv.grantedPassives) or {}

    -- M5 fix: Use per-build b.spec.nodes (never shared b.spec.tree.nodes!), detect any existing Amulet anoint
    -- so we compare replacing it cleanly via removeNodes, skip empty modKey nodes, and step GC every 50 calcs!
    local removeCurrentAnoint = nil
    local amuSlot = b.itemsTab.slots["Amulet"]
    local amuItem = amuSlot and amuSlot.selItemId and b.itemsTab.items[amuSlot.selItemId]
    local amuletLocked = false
    local amuletLockReason = nil
    if amuItem then
        if amuItem.mirrored == true then
            amuletLocked = true
            amuletLockReason = "Equipped Amulet is Mirrored and cannot be instilled"
        elseif amuItem.sanctified == true then
            amuletLocked = true
            amuletLockReason = "Equipped Amulet is Sanctified and cannot be instilled"
        elseif amuItem.corrupted == true then
            amuletLocked = true
            amuletLockReason = "Equipped Amulet is Corrupted and cannot be instilled"
        end
    end
    local existingAnointNids = {}
    if amuItem and type(amuItem.enchantModLines) == "table" then
        for _, ml in ipairs(amuItem.enchantModLines) do
            if ml and type(ml.line) == "string" then
                local cleanLine = ml.line:gsub("%b{}", ""):gsub("%s*%(enchant%)%s*$", ""):match("^%s*(.-)%s*$") or ml.line
                local allocName = cleanLine:match("^Allocates (.+)$")
                if allocName then
                    for nid, node in pairs(b.spec.nodes or {}) do
                        if type(node) == "table" and node.dn == allocName and granted[nid] and not b.spec.allocNodes[nid] then
                            existingAnointNids[#existingAnointNids + 1] = nid
                            break
                        end
                    end
                end
            end
        end
    end
    -- On multi-instill Amulets ("Can have an additional Instilled Modifier"), only replace 1 existing anoint (the last one)
    if #existingAnointNids > 0 then
        removeCurrentAnoint = { [existingAnointNids[#existingAnointNids]] = true }
    end

    local candidates = {}
    for nid, node in pairs(b.spec.nodes or {}) do
        if type(node) == "table"
            and node.type == "Notable"
            and type(node.recipe) == "table"
            and #node.recipe > 0
            and (node.modKey == nil or node.modKey ~= "")
            and not node.ascendancyName
            and not b.spec.allocNodes[nid]
            and not granted[nid]
        then
            candidates[#candidates + 1] = { nid = nid, node = node }
        end
    end
    table.sort(candidates, function(a, b2) return a.nid < b2.nid end)

    local ranked = {}
    for idxC, c in ipairs(candidates) do
        local ov = { addNodes = { [c.node] = true } }
        if removeCurrentAnoint then ov.removeNodes = removeCurrentAnoint end
        local okC, out = pcall(function()
            return ARC_BRIDGE.state.calcFunc(ov, false)
        end)
        if idxC % 50 == 0 then
            collectgarbage("step", 50)
        end
        if okC and out then
            local nm = extract_output_metrics(out, ARC_BRIDGE.state.mainEnv)
            local dPct = safe_dps_pct_delta(baseM.combinedDps, nm.combinedDps)
            local wDelta = nm.worstMaxHit - baseM.worstMaxHit
            local wPct = compute_pct_delta(baseM.worstMaxHit, nm.worstMaxHit)
            local ePct = safe_ehp_pct_delta(baseOut, out, baseM, nm, wPct)
            local sc = (dPct * wDps) + (ePct * wEhp) + (wPct * wMaxHit)

            local stats = {}
            local hasMoM = false
            local hasNotLowMana = false
            if type(c.node.sd) == "table" then
                for _, ln in ipairs(c.node.sd) do
                    if type(ln) == "string" and ln:match("%S") then
                        stats[#stats + 1] = ln
                        local lo = ln:lower()
                        if lo:find("damage is taken from mana before life", 1, true)
                            or lo:find("damage taken from mana before life", 1, true)
                        then
                            hasMoM = true
                        end
                        if lo:find("not on low mana", 1, true)
                            or lo:find("while on full mana", 1, true)
                            or lo:find("while on high mana", 1, true)
                        then
                            hasNotLowMana = true
                        end
                    end
                end
            end

            -- v6.0 Deliverable 5: Penalize MoM / "not on Low Mana" anoint traps (e.g. Chakra of Thought)
            -- when sustained skill mana burn exceeds boss mana recovery!
            local manaWarning = nil
            if manaStarved and (hasMoM or hasNotLowMana) then
                manaWarning = string.format("Drains %s mana on hit / low uptime while attacking/casting", clearSkillName)
                if hasMoM and hasNotLowMana then
                    sc = sc * 0.25
                elseif hasMoM then
                    sc = sc * 0.35
                else
                    sc = sc * 0.45
                end
            end

            if sc > 0.1 then
                local recipe = {}
                for _, oil in ipairs(c.node.recipe) do
                    recipe[#recipe + 1] = tostring(oil)
                end
                ranked[#ranked + 1] = {
                    nodeId = safe_u32(c.nid),
                    name = c.node.dn or ("Node " .. tostring(c.nid)),
                    stats = stats,
                    recipe = recipe,
                    clearDpsPct = dPct,
                    bossDpsPct = nil,
                    ehpPct = ePct,
                    worstMaxHitDelta = wDelta,
                    compositeScore = round_n(sc, 2),
                    manaWarning = manaWarning,
                    _node = c.node,
                }
            end
        end
    end

    table.sort(ranked, function(a, b2) return a.compositeScore > b2.compositeScore end)
    local top = {}
    for i = 1, math.min(#ranked, limit) do
        local rec = ranked[i]
        if bossBaseDps and bossBaseDps > 0.001 and bossIdx and rec._node then
            local ovB = { addNodes = { [rec._node] = true } }
            if removeCurrentAnoint then ovB.removeNodes = removeCurrentAnoint end
            local bEval = eval_boss_skill(b, ovB)
            if bEval then
                rec.bossDpsPct = compute_pct_delta(bossBaseDps, bEval.dps)
            end
        end
        rec._node = nil
        top[i] = rec
    end

    collectgarbage("step", 200)
    return {
        mode = mode,
        evaluatedCount = #candidates,
        recommendations = top,
        amuletLocked = amuletLocked,
        amuletLockReason = amuletLockReason,
        calcMs = safe_u32(GetTime() - t0),
    }
end

function ARC_BRIDGE.compute_node_power(req)
    local t0 = GetTime()
    req = type(req) == "table" and req or {}
    local b = __mainObject__.main.modes["BUILD"]
    if not ARC_BRIDGE.state.calcFunc or not ARC_BRIDGE.state.calcBase then
        refresh_warm_calculators()
    end

    local mode = (opt_str(req.mode) or "balanced"):lower()
    local wDps, wEhp, wMaxHit = mode_weights_lua(mode)
    local limit = opt_num(req.limit) or 120
    local baseOut = ARC_BRIDGE.state.calcBase
    local baseM = extract_output_metrics(baseOut, ARC_BRIDGE.state.mainEnv)
    local baseLifeUnres = safe_num(baseOut and baseOut.LifeUnreserved, baseM.life)
    local curAsc = b.spec.curAscendClassName or ""
    local granted = (b.calcsTab and b.calcsTab.mainEnv and b.calcsTab.mainEnv.grantedPassives) or {}
    local allocNodes = b.spec.allocNodes or {}

    local targetMap = {}
    local pathById = {}
    local hasExplicit = false
    if type(req.nodeIds) == "table" and #req.nodeIds > 0 then
        hasExplicit = true
        for _, nid in ipairs(req.nodeIds) do
            local n = opt_num(nid)
            local node = n and b.spec.nodes[n]
            if node and not allocNodes[n] and not granted[n] then
                targetMap[n] = node
                pathById[n] = { n }
            end
        end
    end
    if type(req.stringIds) == "table" and #req.stringIds > 0 then
        hasExplicit = true
        local strMap = get_string_id_map(b.spec)
        for _, sid in ipairs(req.stringIds) do
            local nid = opt_str(sid) and strMap[sid]
            local node = nid and b.spec.nodes[nid]
            if node and not allocNodes[nid] and not granted[nid] then
                targetMap[nid] = node
                pathById[nid] = { nid }
            end
        end
    end

    -- Default: Shortest-path BFS up to 5 hops out from all currently allocated nodes!
    -- Includes all 1-2 hop nodes (for adjacent heatmap) + all Notables/Keystones up to 5 hops (for real DPS/pt upgrades).
    if not hasExplicit then
        local visitedDist = {}
        local parentOf = {}
        local frontier = {}
        local frontierCount = 0
        for nid, node in pairs(allocNodes) do
            visitedDist[nid] = 0
            frontier[nid] = node
            frontierCount = frontierCount + 1
        end
        if frontierCount == 0 then
            -- Fallback to class start if brand-new build has 0 allocated nodes
            for nid, node in pairs(b.spec.nodes or {}) do
                if node.type == "ClassStart" and node.classesStart then
                    for _, clsName in ipairs(node.classesStart) do
                        if clsName == b.spec.curClassName then
                            visitedDist[nid] = 0
                            frontier[nid] = node
                            break
                        end
                    end
                end
            end
        end

        local maxHops = 5
        for hop = 1, maxHops do
            local nextFrontier = {}
            for fNid, fNode in pairs(frontier) do
                for _, linked in ipairs(fNode.linked or {}) do
                    local lnid = linked and linked.id
                    local specNode = lnid and b.spec.nodes[lnid]
                    if specNode and not allocNodes[lnid] and not granted[lnid] and visitedDist[lnid] == nil then
                        local ascOk = (not specNode.ascendancyName) or (specNode.ascendancyName == curAsc)
                        local unlockOk = true
                        if type(specNode.unlockConstraint) == "table" then
                            local reqAsc = specNode.unlockConstraint.ascendancy
                            if reqAsc and reqAsc ~= "" and reqAsc ~= curAsc then
                                unlockOk = false
                            end
                            if unlockOk and type(specNode.unlockConstraint.nodes) == "table" then
                                for _, reqNid in ipairs(specNode.unlockConstraint.nodes) do
                                    if not allocNodes[reqNid] and not granted[reqNid] then
                                        unlockOk = false
                                        break
                                    end
                                end
                            end
                        end
                        if unlockOk and type(specNode.variantRequirement) == "table" and b.spec and type(b.spec.IsNodeVariantVisible) == "function" then
                            if not specNode.variantRequirement.effectId or not b.spec:IsNodeVariantVisible(specNode) then
                                unlockOk = false
                            end
                        end
                        if ascOk and unlockOk and specNode.type ~= "ClassStart" and specNode.type ~= "AscendClassStart" then
                            -- v7.0.9: Traverse THROUGH pass-through Jewel Sockets (16 multi-connection sockets in 1.0)
                            -- while keeping bare empty Sockets out of targetMap!
                            visitedDist[lnid] = hop
                            parentOf[lnid] = fNid
                            nextFrontier[lnid] = specNode
                            if specNode.type ~= "Socket" and (hop <= 2 or specNode.type == "Notable" or specNode.type == "Keystone") then
                                targetMap[lnid] = specNode
                            end
                        end
                    end
                end
            end
            frontier = nextFrontier
        end

        -- Reconstruct shortest unallocated path to each candidate
        for nid, _ in pairs(targetMap) do
            local rev = {}
            local cur = nid
            local guard = 0
            while cur and (visitedDist[cur] or 0) > 0 and guard < 12 do
                rev[#rev + 1] = cur
                cur = parentOf[cur]
                guard = guard + 1
            end
            local fwd = {}
            for i = #rev, 1, -1 do
                fwd[#fwd + 1] = rev[i]
            end
            pathById[nid] = fwd
        end
    end

    local targets = {}
    for nid, node in pairs(targetMap) do
        local p = pathById[nid] or { nid }
        local isMajor = (node.type == "Notable" or node.type == "Keystone") and 0 or 1
        targets[#targets + 1] = { nid = nid, node = node, path = p, hops = math.max(1, #p), majorRank = isMajor }
    end
    table.sort(targets, function(a, b2)
        if a.hops ~= b2.hops then
            if a.hops == 1 or b2.hops == 1 then return a.hops < b2.hops end
            if a.majorRank ~= b2.majorRank then return a.majorRank < b2.majorRank end
            return a.hops < b2.hops
        end
        if a.majorRank ~= b2.majorRank then return a.majorRank < b2.majorRank end
        return a.nid < b2.nid
    end)
    if not hasExplicit and #targets > 165 then
        local trimmed = {}
        for i = 1, 165 do trimmed[i] = targets[i] end
        targets = trimmed
    end

    local entries = {}
    local maxScorePerPt = 0.001
    for idxT, t in ipairs(targets) do
        local addMap = {}
        for _, pid in ipairs(t.path) do
            local pn = b.spec.nodes[pid]
            if pn then addMap[pn] = true end
        end
        local okC, out = pcall(function()
            return ARC_BRIDGE.state.calcFunc({ addNodes = addMap }, false)
        end)
        if idxT % 50 == 0 then
            collectgarbage("step", 50)
        end
        if okC and out then
            local nm = extract_output_metrics(out, ARC_BRIDGE.state.mainEnv)
            local dPct = safe_dps_pct_delta(baseM.combinedDps, nm.combinedDps)
            local wDelta = nm.worstMaxHit - baseM.worstMaxHit
            local wPct = compute_pct_delta(baseM.worstMaxHit, nm.worstMaxHit)
            local ePct = safe_ehp_pct_delta(baseOut, out, baseM, nm, wPct)
            local sc = (dPct * wDps) + (ePct * wEhp) + (wPct * wMaxHit)
            local hops = t.hops
            local scPerPt = sc / hops
            if scPerPt > maxScorePerPt then maxScorePerPt = scPerPt end
            local pathOut = {}
            for _, pid in ipairs(t.path) do
                pathOut[#pathOut + 1] = safe_u32(pid)
            end
            entries[#entries + 1] = {
                nodeId = safe_u32(t.nid),
                stringId = tostring(t.node.stringId or ""),
                name = t.node.dn or ("Node " .. tostring(t.nid)),
                nodeType = tostring(t.node.type or "Normal"),
                isAsc = (t.node.ascendancyName ~= nil and t.node.ascendancyName ~= ""),
                clearDpsPct = dPct,
                ehpPct = ePct,
                worstMaxHitDelta = wDelta,
                compositeScore = round_n(sc, 2),
                normalizedPower = 0,
                hops = safe_u32(hops),
                dpsPerPoint = round_n(dPct / hops, 2),
                ehpPerPoint = round_n(ePct / hops, 2),
                scorePerPoint = round_n(scPerPt, 2),
                pathNodeIds = pathOut,
            }
        end
    end

    table.sort(entries, function(a, b2)
        if a.scorePerPoint ~= b2.scorePerPoint then
            return a.scorePerPoint > b2.scorePerPoint
        end
        return a.compositeScore > b2.compositeScore
    end)
    local outNodes = {}
    for i = 1, math.min(#entries, limit) do
        local e = entries[i]
        e.normalizedPower = (e.scorePerPoint > 0 and maxScorePerPt > 0) and round_n(math.min(1.0, e.scorePerPoint / maxScorePerPt), 3) or 0
        outNodes[i] = e
    end

    -- Refund / Respec Candidates: test removing removable allocated leaf nodes & dead-end notable branches (1-4 pts)
    local refundCandidates = {}
    if not hasExplicit then
        local startIds = {}
        local allocIds = {}
        local allocSet = {}
        for nid, node in pairs(allocNodes) do
            if type(node) == "table" and not granted[nid] then
                if node.type == "ClassStart" or node.type == "AscendClassStart" then
                    allocIds[#allocIds + 1] = nid
                    allocSet[nid] = true
                    startIds[#startIds + 1] = nid
                elseif not node.isQuestReward
                    and not node.isFreeAllocate
                    and node.type ~= "OnlyImage"
                then
                    allocIds[#allocIds + 1] = nid
                    allocSet[nid] = true
                end
            end
        end
        if #startIds > 0 and #allocIds >= 4 then
            local function disconnected_if_removed(skipId)
                local seen = {}
                local queue = {}
                local qHead = 1
                for _, sid in ipairs(startIds) do
                    if sid ~= skipId then
                        seen[sid] = true
                        queue[#queue + 1] = sid
                    end
                end
                while qHead <= #queue do
                    local cid = queue[qHead]
                    qHead = qHead + 1
                    local cNode = allocNodes[cid]
                    if cNode and cNode.linked then
                        for _, linked in ipairs(cNode.linked) do
                            local lnid = linked and linked.id
                            if lnid and lnid ~= skipId and allocSet[lnid] and not seen[lnid] then
                                seen[lnid] = true
                                queue[#queue + 1] = lnid
                            end
                        end
                    end
                end
                local removed = {}
                for _, aid in ipairs(allocIds) do
                    local n = allocNodes[aid]
                    if n and n.type ~= "ClassStart" and n.type ~= "AscendClassStart" and not seen[aid] then
                        removed[#removed + 1] = aid
                    end
                end
                return removed
            end

            local refWork = {}
            local seenSig = {}
            for _, aid in ipairs(allocIds) do
                local n = allocNodes[aid]
                if n and n.type ~= "ClassStart" and n.type ~= "AscendClassStart" and n.type ~= "Socket" then
                    local removed = disconnected_if_removed(aid)
                    if #removed >= 1 and #removed <= 4 then
                        local hasSocket = false
                        for _, rid in ipairs(removed) do
                            if allocNodes[rid] and allocNodes[rid].type == "Socket" then
                                hasSocket = true
                                break
                            end
                        end
                        if not hasSocket then
                            table.sort(removed)
                            local sig = table.concat(removed, ",")
                            if not seenSig[sig] then
                                seenSig[sig] = true
                                local isMajor = (n.type == "Notable" or n.type == "Keystone") and 0 or 1
                                refWork[#refWork + 1] = {
                                    nid = aid,
                                    node = n,
                                    removed = removed,
                                    majorRank = isMajor,
                                }
                            end
                        end
                    end
                end
            end

            table.sort(refWork, function(a, b2)
                if a.majorRank ~= b2.majorRank then return a.majorRank < b2.majorRank end
                if #a.removed ~= #b2.removed then return #a.removed > #b2.removed end
                return a.nid < b2.nid
            end)

            local maxRefEval = math.min(#refWork, 36)
            for i = 1, maxRefEval do
                local rw = refWork[i]
                local remMap = {}
                local remOut = {}
                for _, rid in ipairs(rw.removed) do
                    local rn = allocNodes[rid] or b.spec.nodes[rid]
                    if rn then remMap[rn] = true end
                    remMap[rid] = true
                    remOut[#remOut + 1] = safe_u32(rid)
                end
                local okR, outR = pcall(function()
                    return ARC_BRIDGE.state.calcFunc({ removeNodes = remMap }, false)
                end)
                if okR and outR then
                    local nm = extract_output_metrics(outR, ARC_BRIDGE.state.mainEnv)
                    local hasAttrBlk = check_advisor_attr_blocker(b, baseOut, outR, baseM, nm)
                    local hasSpiritBlk = (nm.spiritUnreserved < 0 and nm.spiritUnreserved < baseM.spiritUnreserved)
                        or ((nm.spiritUnreservedStrict or 0) < 0 and (nm.spiritUnreservedStrict or 0) < (baseM.spiritUnreservedStrict or 0))
                    local breaksCap = check_advisor_res_cap_break(baseM, nm, baseOut, outR)
                    local disablesMain = (baseM.combinedDps > 0.001 and nm.combinedDps <= 0.001)
                    local lifeZero = (outR.LifeUnreserved ~= nil and safe_num(outR.LifeUnreserved, nm.life) <= 0 and baseLifeUnres > 0)
                    if not (hasAttrBlk or hasSpiritBlk or breaksCap or disablesMain or lifeZero) then
                        local dPct = safe_dps_pct_delta(baseM.combinedDps, nm.combinedDps)
                        local wPct = compute_pct_delta(baseM.worstMaxHit, nm.worstMaxHit)
                        local ePct = safe_ehp_pct_delta(baseOut, outR, baseM, nm, wPct)
                        -- Loss is positive when removing hurts DPS/eHP; <= 0 means free/beneficial refund!
                        local loss = -((dPct * wDps) + (ePct * wEhp) + (wPct * wMaxHit))
                        local pts = math.max(1, #rw.removed)
                        refundCandidates[#refundCandidates + 1] = {
                            nodeId = safe_u32(rw.nid),
                            stringId = tostring(rw.node.stringId or ""),
                            name = rw.node.dn or ("Node " .. tostring(rw.nid)),
                            nodeType = tostring(rw.node.type or "Normal"),
                            isAsc = (rw.node.ascendancyName ~= nil and rw.node.ascendancyName ~= ""),
                            pointsFreed = safe_u32(pts),
                            clearDpsPct = dPct,
                            ehpPct = ePct,
                            compositeLoss = round_n(loss, 2),
                            lossPerPoint = round_n(loss / pts, 2),
                            removedNodeIds = remOut,
                        }
                    end
                end
            end

            table.sort(refundCandidates, function(a, b2)
                if a.lossPerPoint ~= b2.lossPerPoint then
                    return a.lossPerPoint < b2.lossPerPoint
                end
                return a.pointsFreed > b2.pointsFreed
            end)
            if #refundCandidates > 12 then
                local topRef = {}
                for i = 1, 12 do topRef[i] = refundCandidates[i] end
                refundCandidates = topRef
            end
        end
    end

    collectgarbage("step", 200)
    return {
        mode = mode,
        evaluatedCount = #targets,
        nodes = outNodes,
        refundCandidates = refundCandidates,
        isMinionDps = baseM.isMinionDps and true or false,
        calcMs = safe_u32(GetTime() - t0),
    }
end

-- =========================================================================
-- v5.2 PASS 1: FULL MULTI-CLASS POE 2 1.0 PASSIVE TREE ATLAS EXPORT
-- Exports all ~4,500+ nodes, classes, ascendancies, orbital arcs & groups
-- directly from build.spec.tree (TreeData/1_0/tree.lua).
-- =========================================================================

local function classify_tree_glyph(kind, name, stats)
    if kind == "classStart" or kind == "ascStart" then return "crest" end
    if kind == "jewel" then return "jewel" end
    local blob = (tostring(name or "") .. " " .. table.concat(stats or {}, " ")):lower()
    if blob:find("crossbow", 1, true) or blob:find("bolt", 1, true) or blob:find("reload", 1, true) then return "crossbow" end
    if blob:find("movement speed", 1, true) or blob:find("move speed", 1, true) or (blob:find("evasion", 1, true) and blob:find("sprint", 1, true)) then return "boot" end
    if blob:find("lightning", 1, true) or blob:find("shock", 1, true) or blob:find("electrocute", 1, true) then return "lightning" end
    if blob:find("leech", 1, true) or blob:find("life on kill", 1, true) or blob:find("blood", 1, true) then return "leech" end
    if blob:find("mana", 1, true) or blob:find("spirit", 1, true) or blob:find("spell", 1, true) then return "mana" end
    if blob:find("projectile", 1, true) or blob:find("bow", 1, true) or blob:find("arrow", 1, true) or blob:find("spear", 1, true) then return "projectile" end
    if blob:find("critical", 1, true) or blob:find("crit", 1, true) then return "crit" end
    if blob:find("attack speed", 1, true) or blob:find("skill speed", 1, true) or blob:find("cast speed", 1, true) then return "speed" end
    if blob:find("armour", 1, true) or blob:find("evasion", 1, true) or blob:find("energy shield", 1, true) or blob:find("block", 1, true) or blob:find("resistance", 1, true) then return "shield" end
    if blob:find("elemental", 1, true) or blob:find("fire", 1, true) or blob:find("cold", 1, true) or blob:find("chaos", 1, true) then return "elemental" end
    if blob:find("strength", 1, true) or blob:find("dexterity", 1, true) or blob:find("intelligence", 1, true) or blob:find("attribute", 1, true) then return "attr" end
    return "sword"
end

local function is_finite_num(v)
    return type(v) == "number" and v == v and math.abs(v) < math.huge
end

function ARC_BRIDGE.export_tree_atlas()
    local t0 = GetTime()
    local main = __mainObject__ and __mainObject__.main
    local b = (main and main.modes and main.modes["BUILD"]) or build
    -- Gate #1 Fix #2: Always export latestTreeVersion from main.tree so importing a 0_4/0_5 build
    -- can NEVER poison the cached 1_0 full atlas!
    local tree = (main and main.tree and latestTreeVersion and main.tree[latestTreeVersion])
        or (b and b.latestTree)
        or (b and b.spec and b.spec.tree)
    if not tree then
        return { ok = false, fullAtlas = false, error = "PoB2 passive tree not loaded" }
    end

    -- 1. Export all classes & ascendancies metadata
    local classes = {}
    local mercStartKey = ""
    local gemlingStartKey = ""
    local sortedClassIds = {}
    for cid, _ in pairs(tree.classes or {}) do
        if type(cid) == "number" then
            sortedClassIds[#sortedClassIds + 1] = cid
        end
    end
    table.sort(sortedClassIds)
    for _, cid in ipairs(sortedClassIds) do
        local c = tree.classes[cid]
        if type(c) == "table" and c.name then
            local sk = c.startNodeId and tostring(c.startNodeId) or ""
            if c.name == "Mercenary" then mercStartKey = sk end
            local ascs = {}
            local ascKeys = {}
            for aid, a in pairs(c.classes or c.ascendancies or {}) do
                if type(aid) == "number" and aid > 0 and type(a) == "table" and a.name and a.name ~= "None" then
                    ascKeys[#ascKeys + 1] = aid
                end
            end
            table.sort(ascKeys)
            for _, aid in ipairs(ascKeys) do
                local a = (c.classes or c.ascendancies)[aid]
                local aId = opt_str(a.id) or opt_str(a.name) or ""
                local aName = opt_str(a.name) or aId
                local aStart = a.startNodeId and tostring(a.startNodeId) or ""
                if aName == "Gemling Legionnaire" or aId == "Gemling Legionnaire" then
                    gemlingStartKey = aStart
                end
                ascs[#ascs + 1] = {
                    id = aId,
                    name = aName,
                    internalId = opt_str(a.internalId) or "",
                    replaces = opt_str(a.replace),
                    startKey = aStart,
                }
            end
            classes[#classes + 1] = {
                name = tostring(c.name),
                integerId = safe_u32(c.integerId or cid),
                startKey = sk,
                ascendancies = (#ascs > 0) and ascs or nil,
            }
        end
    end

    -- 2. Export all valid tree nodes (main + all ascendancies)
    local nodes = {}
    local exportedById = {}
    local groupNodeCounts = {}
    local groupAsc = {}
    local minX, maxX, minY, maxY = math.huge, -math.huge, math.huge, -math.huge

    local sortedNodeIds = {}
    for nid, node in pairs(tree.nodes or {}) do
        if type(nid) == "number" and is_exportable_tree_node(node)
           and is_finite_num(node.x) and is_finite_num(node.y) then
            sortedNodeIds[#sortedNodeIds + 1] = nid
        end
    end
    table.sort(sortedNodeIds)

    for _, nid in ipairs(sortedNodeIds) do
        local node = tree.nodes[nid]
        local nx = round_n(node.x, 1)
        local ny = round_n(node.y, 1)
        if not node.ascendancyName then
            if nx < minX then minX = nx end
            if nx > maxX then maxX = nx end
            if ny < minY then minY = ny end
            if ny > maxY then maxY = ny end
        end

        local kind = "small"
        if node.type == "ClassStart" then kind = "classStart"
        elseif node.type == "AscendClassStart" then kind = "ascStart"
        elseif node.type == "Keystone" then kind = "keystone"
        elseif node.type == "Notable" then kind = "notable"
        elseif node.type == "Socket" or node.isJewelSocket then kind = "jewel"
        end

        local stats = {}
        for _, line in ipairs(node.sd or node.stats or {}) do
            if type(line) == "string" and line ~= "" then
                stats[#stats + 1] = line
            end
        end

        local recipe = nil
        if type(node.recipe) == "table" and #node.recipe > 0 then
            recipe = {}
            for _, em in ipairs(node.recipe) do
                if type(em) == "string" and em ~= "" then
                    recipe[#recipe + 1] = em
                end
            end
            if #recipe == 0 then recipe = nil end
        end

        local classesStart = nil
        if type(node.classesStart) == "table" and #node.classesStart > 0 then
            classesStart = {}
            for _, cn in ipairs(node.classesStart) do
                if type(cn) == "string" and cn ~= "" then
                    classesStart[#classesStart + 1] = cn
                end
            end
            if #classesStart == 0 then classesStart = nil end
        end

        local ascName = opt_str(node.ascendancyName) or ""
        if ascName == "Gemling Legionnaire" and kind == "ascStart" and gemlingStartKey == "" then
            gemlingStartKey = tostring(nid)
        end
        local gid = node.g
        if gid then
            groupNodeCounts[gid] = (groupNodeCounts[gid] or 0) + 1
            if ascName ~= "" then groupAsc[gid] = ascName end
        end

        -- v7.0.7: Export class/ascendancy switchable node variants (Witch vs Sorceress, Duelist vs Mercenary,
        -- Huntress vs Ranger, Warrior vs Marauder, Shadow vs Monk, Druid vs Templar, Abyssal Lich vs Lich!)
        local switchOptions = nil
        if node.isSwitchable and type(node.options) == "table" then
            local optsOut = {}
            local anyOpt = false
            for optCls, swNode in pairs(node.options) do
                if type(optCls) == "string" and optCls ~= "" and type(swNode) == "table" then
                    local swName = opt_str(swNode.dn or swNode.name) or ""
                    local swStats = {}
                    for _, sline in ipairs(swNode.sd or swNode.stats or {}) do
                        if type(sline) == "string" and sline ~= "" then
                            swStats[#swStats + 1] = sline
                        end
                    end
                    if swName ~= "" or #swStats > 0 then
                        optsOut[optCls] = {
                            name = swName,
                            stats = (#swStats > 0) and swStats or nil,
                            glyph = classify_tree_glyph(kind, swName, swStats),
                        }
                        anyOpt = true
                    end
                end
            end
            if anyOpt then switchOptions = optsOut end
        end

        local variantOptions = nil
        if node.isMultipleChoiceVariant and type(node.options) == "table" then
            local vOpts = {}
            local anyVOpt = false
            for _, opt in ipairs(node.options) do
                if type(opt) == "table" and opt.effectId ~= nil then
                    local effNum = opt_num(opt.effectId)
                    if effNum and effNum > 0 then
                        local vStats = {}
                        for _, sline in ipairs(opt.sd or opt.stats or {}) do
                            if type(sline) == "string" and sline ~= "" then
                                vStats[#vStats + 1] = sline
                            end
                        end
                        vOpts[tostring(math.floor(effNum))] = {
                            name = opt_str(opt.name or opt.dn) or "",
                            stats = vStats,
                        }
                        anyVOpt = true
                    end
                end
            end
            if anyVOpt then variantOptions = vOpts end
        end

        local variantReq = nil
        if type(node.variantRequirement) == "table" and node.variantRequirement.nodeId ~= nil then
            local vrNode = opt_num(node.variantRequirement.nodeId)
            if vrNode then
                local vrEff = opt_num(node.variantRequirement.effectId)
                variantReq = {
                    nodeId = safe_u32(vrNode),
                    effectId = (vrEff and vrEff > 0) and math.floor(vrEff) or nil,
                }
            end
        end

        local unlockAsc = nil
        local unlockNodes = nil
        if type(node.unlockConstraint) == "table" then
            unlockAsc = opt_str(node.unlockConstraint.ascendancy)
            if type(node.unlockConstraint.nodes) == "table" and #node.unlockConstraint.nodes > 0 then
                unlockNodes = {}
                for _, uNid in ipairs(node.unlockConstraint.nodes) do
                    local uVal = opt_num(uNid)
                    if uVal then unlockNodes[#unlockNodes + 1] = safe_u32(uVal) end
                end
                if #unlockNodes == 0 then unlockNodes = nil end
            end
        end

        exportedById[nid] = node
        nodes[#nodes + 1] = {
            key = tostring(nid),
            id = opt_str(node.iname or node.stringId) or "",
            name = opt_str(node.dn or node.name) or "",
            kind = kind,
            x = nx,
            y = ny,
            asc = ascName,
            classesStart = classesStart,
            stats = (#stats > 0) and stats or nil,
            recipe = recipe,
            glyph = classify_tree_glyph(kind, node.dn or node.name, stats),
            group = gid and tostring(gid) or "",
            switchOptions = switchOptions,
            isFreeAllocate = node.isFreeAllocate and true or nil,
            isOnlyWeaponSet = node.isOnlyWeaponSet and true or nil,
            isMultipleChoice = node.isMultipleChoice and true or nil,
            isMultipleChoiceOption = node.isMultipleChoiceOption and true or nil,
            isMultipleChoiceVariant = node.isMultipleChoiceVariant and true or nil,
            variantRequirement = variantReq,
            containJewelSocket = node.containJewelSocket and true or nil,
            unlockAsc = unlockAsc,
            unlockNodes = unlockNodes,
            variantOptions = variantOptions,
        }
    end

    -- 3. Export deduplicated edges with exact PoE 2 orbital arc centers (PassiveTree.lua math)
    local edges = {}
    local seenEdge = {}
    local orbitRadii = tree.orbitRadii or {}
    local scaleImg = safe_num(tree.scaleImage, 1)

    for _, nid in ipairs(sortedNodeIds) do
        local node = exportedById[nid]
        for _, conn in ipairs(node.connections or {}) do
            local oid = conn.id
            local other = exportedById[oid]
            if other and oid ~= nid and (opt_str(node.ascendancyName) or "") == (opt_str(other.ascendancyName) or "") then
                local lo = nid < oid and nid or oid
                local hi = nid < oid and oid or nid
                local ek = tostring(lo) .. ":" .. tostring(hi)
                if not seenEdge[ek] then
                    seenEdge[ek] = true
                    local cx, cy = nil, nil
                    local cOrbit = safe_num(conn.orbit, 0)
                    if cOrbit ~= 0 and orbitRadii[math.abs(cOrbit) + 1] then
                        local r = orbitRadii[math.abs(cOrbit) + 1] * scaleImg
                        local dx, dy = other.x - node.x, other.y - node.y
                        local dist = math.sqrt(dx * dx + dy * dy)
                        if dist > 0.1 and dist < r * 2 then
                            local perp = math.sqrt(r * r - (dist * dist) / 4) * (cOrbit > 0 and 1 or -1)
                            cx = round_n(node.x + dx / 2 + perp * (dy / dist), 1)
                            cy = round_n(node.y + dy / 2 - perp * (dx / dist), 1)
                        end
                    elseif node.g and node.g == other.g and node.o and node.o == other.o and node.o > 0 and cOrbit == 0 and node.group then
                        cx = round_n(node.group.x * scaleImg, 1)
                        cy = round_n(node.group.y * scaleImg, 1)
                    end
                    edges[#edges + 1] = {
                        a = tostring(nid),
                        b = tostring(oid),
                        cx = cx,
                        cy = cy,
                    }
                end
            end
        end
    end

    -- 4. Export non-proxy constellation groups + orbit radii
    local groups = {}
    local sortedGids = {}
    for gid, cnt in pairs(groupNodeCounts) do
        if cnt > 0 then sortedGids[#sortedGids + 1] = gid end
    end
    table.sort(sortedGids, function(a, b2) return tostring(a) < tostring(b2) end)

    for _, gid in ipairs(sortedGids) do
        local g = tree.groups and tree.groups[gid]
        if type(g) == "table" and not g.isProxy and is_finite_num(g.x) and is_finite_num(g.y) then
            local radii = {}
            local seenR = {}
            for _, orb in ipairs(g.orbits or {}) do
                local rad = orbitRadii[orb + 1]
                if is_finite_num(rad) and rad > 0 and not seenR[rad] then
                    seenR[rad] = true
                    radii[#radii + 1] = round_n(rad * scaleImg, 1)
                end
            end
            -- Gate #1 Fix #5: skip empty-orbit groups (draw nothing, saves >60% JSON payload & redraw loop cost)
            if #radii > 0 then
                table.sort(radii)
                local gAsc = groupAsc[gid] or opt_str(g.ascendancyName) or ""
                groups[#groups + 1] = {
                    id = tostring(gid),
                    x = round_n(g.x * scaleImg, 1),
                    y = round_n(g.y * scaleImg, 1),
                    isAsc = gAsc ~= "",
                    asc = gAsc,
                    radii = radii,
                    count = safe_u32(groupNodeCounts[gid]),
                }
            end
        end
    end

    if minX == math.huge then minX, maxX, minY, maxY = -12000, 12000, -12000, 12000 end
    collectgarbage("step", 200)
    return {
        ok = true,
        fullAtlas = true,
        treeVersion = opt_str(tree.treeVersion) or "1_0",
        minX = minX,
        maxX = maxX,
        minY = minY,
        maxY = maxY,
        mercStartKey = mercStartKey,
        gemlingStartKey = gemlingStartKey,
        classes = (#classes > 0) and classes or nil,
        nodes = (#nodes > 0) and nodes or nil,
        edges = (#edges > 0) and edges or nil,
        groups = (#groups > 0) and groups or nil,
        exportMs = safe_u32(GetTime() - t0),
    }
end

-- v5.2.2 / v7.0.9 / v7.2.0: Export complete deduplicated PoE 2 Skill, Spirit & Support Gem catalog from live PoB2 data
-- Filters out item/tree/unique-triggered skills (e.g. Staff-only Unleash, UniqueEarthboundTriggeredSpark),
-- keys by `name|isSup` so Active & Support gems sharing a name never overwrite each other, and exports
-- PoE 2 1.0 Lineage, Spirit cost, support flat Spirit, and strict reservationMultiplier metadata.
function ARC_BRIDGE.list_gems()
    local b = __mainObject__.main.modes["BUILD"]
    local rawGems = (b and b.data and b.data.gems) or {}
    local skillsTable = (b and b.data and b.data.skills) or {}
    local byKey = {}
    for _, g in pairs(rawGems) do
        local ge = (type(g) == "table") and (g.grantedEffect or (g.grantedEffectId and skillsTable[g.grantedEffectId])) or nil
        local isItemOrTree = (type(g) == "table")
            and ((g.uniqueTriggered == true) or (ge and (ge.fromItem == true or ge.fromTree == true)))
        if type(g) == "table" and not isItemOrTree and type(g.name) == "string" and g.name ~= "" then
            local nm = g.name
            local lo = string.lower(nm)
            local tags = type(g.tags) == "table" and g.tags or {}
            local gType = opt_str(g.gemType) or ""
            local isSup = (tags.support == true) or (gType == "Support")
            local isLineage = (tags.lineage == true)

            local lvl1 = ge and ge.levels and ge.levels[1] or nil
            if not lvl1 and ge and type(ge.levels) == "table" then
                local minLv = nil
                for k, v in pairs(ge.levels) do
                    if type(k) == "number" and type(v) == "table" and (not minLv or k < minLv) then
                        minLv = k
                        lvl1 = v
                    end
                end
            end

            local spiritCost = 0
            local supportSpiritFlat = 0
            local reservationMult = 1.0
            -- STRICT: ONLY read reservationMultiplier; NEVER fall back to manaMultiplier!
            if lvl1 and lvl1.reservationMultiplier ~= nil then
                reservationMult = round_n(1.0 + (safe_num(lvl1.reservationMultiplier, 0) / 100.0), 2)
            end

            if isSup then
                supportSpiritFlat = safe_i64(lvl1 and lvl1.spiritReservationFlat or 0)
            else
                local rawSp = lvl1 and lvl1.spiritReservationFlat or nil
                if rawSp == nil and lvl1 and type(lvl1.cost) == "table" then
                    rawSp = lvl1.cost.Spirit
                end
                if rawSp == nil and ge and type(ge.statSets) == "table" then
                    for _, ss in ipairs(ge.statSets) do
                        if type(ss) == "table" and type(ss.constantStats) == "table" then
                            for _, cs in ipairs(ss.constantStats) do
                                if type(cs) == "table" and (
                                    cs[1] == "blasphemy_base_spirit_reservation_per_socketed_curse"
                                    or cs[1] == "enduring_legacy_base_spirit_reservation_per_socketed_banner"
                                ) then
                                    rawSp = cs[2]
                                    break
                                end
                            end
                        end
                        if rawSp ~= nil then break end
                    end
                end
                spiritCost = safe_i64(rawSp or 0)
            end

            local isSp = (not isSup) and (
                (tags.persistent == true)
                or (tags.buff == true)
                or (gType == "Buff")
                or (spiritCost > 0)
            )
            local rS = opt_num(g.reqStr) or 0
            local rD = opt_num(g.reqDex) or 0
            local rI = opt_num(g.reqInt) or 0
            local col = "w"
            if rS > 0 or rD > 0 or rI > 0 then
                if rD >= rS and rD >= rI then col = "g"
                elseif rS >= rD and rS >= rI then col = "r"
                else col = "b" end
            end
            local tier = safe_u32(g.Tier or 0)
            local dedupKey = lo .. "|" .. (isSup and "sup" or "act")
            local existing = byKey[dedupKey]
            if not existing or (tier > 0 and existing.tier == 0) then
                byKey[dedupKey] = {
                    name = nm,
                    isSupport = isSup,
                    isSpirit = isSp,
                    isLineage = isLineage,
                    spiritCost = spiritCost,
                    supportSpiritFlat = supportSpiritFlat,
                    reservationMult = reservationMult,
                    color = col,
                    tier = tier,
                    tags = opt_str(g.tagString) or "",
                    gemType = gType,
                }
            end
        end
    end
    local out = {}
    for _, v in pairs(byKey) do
        out[#out + 1] = v
    end
    table.sort(out, function(a, c)
        if a.name ~= c.name then return a.name < c.name end
        return (a.isSupport and 1 or 0) < (c.isSupport and 1 or 0)
    end)
    return {
        ok = true,
        gems = out,
        total = #out,
    }
end
