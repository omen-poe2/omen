-- Omen v7.3 — Embedded Path of Building 2 Lua Bridge
-- Runs inside the dedicated warm LuaJIT worker thread after Launch.lua boot.
-- Provides deterministic, slot-validated, memory-safe, zero-ilvl-bias PoB2 calculations.

ARC_BRIDGE = ARC_BRIDGE or {}
ARC_BRIDGE.state = {
    clearSkillIndex = 1,
    bossSkillIndex = nil,
    calcFunc = nil,
    calcBase = nil,
    mainEnv = nil,
    bossCalcBase = nil,
    bossProfile = nil,
    bossEvalContext = nil,
    bossBaseEval = nil,
    queryMods = nil,
    tradeHelpers = nil,
    stringIdToNodeId = nil,
    autoResistancePenalty = true,
    mirroredSwapSlots = false,
    importedConfigInputs = nil,
    lastSyncMs = 0,
    totalCalcs = 0,
}

-- Ensure every fresh build reset clears stale mirroredSwapSlots & importedConfigInputs state cleanly
-- AND guards upstream PoB2 ImportTab.lua:383 (`self.exportItemSetId = value.key`) when a prior malformed
-- XML left itemsTab.itemSetOrderList empty before CloseBuild()/SetMode("BUILD").
if type(arc_new_build) == "function" and not ARC_BRIDGE._wrappedNewBuild then
    local orig_arc_new_build = arc_new_build
    arc_new_build = function(...)
        ARC_BRIDGE.state.mirroredSwapSlots = false
        ARC_BRIDGE.state.importedConfigInputs = nil
        local curB = __mainObject__ and __mainObject__.main and __mainObject__.main.modes and __mainObject__.main.modes["BUILD"]
        if curB and curB.itemsTab and (type(curB.itemsTab.itemSetOrderList) ~= "table" or #curB.itemsTab.itemSetOrderList == 0) then
            curB.itemsTab.itemSets = curB.itemsTab.itemSets or { [1] = { id = 1, title = "Default" } }
            curB.itemsTab.itemSetOrderList = { 1 }
            curB.itemsTab.activeItemSetId = 1
        end
        return orig_arc_new_build(...)
    end
    ARC_BRIDGE._wrappedNewBuild = true
end

local function opt_str(v)
    if type(v) == "string" and v ~= "" then return v end
    return nil
end

local function opt_num(v)
    if type(v) == "number" and v == v and v ~= math.huge and v ~= -math.huge then return v end
    if type(v) == "string" then return tonumber(v) end
    return nil
end

local function safe_num(v, default)
    if type(v) ~= "number" or v ~= v or v == math.huge or v == -math.huge then
        return default or 0
    end
    return v
end

local function safe_u32(v)
    local n = safe_num(v, 0)
    if n < 0 then return 0 end
    if n > 4294967295 then return 4294967295 end
    return math.floor(n + 0.5)
end

local function safe_i64(v)
    local n = safe_num(v, 0)
    if n >= 0 then
        return math.floor(n + 0.5)
    end
    return math.ceil(n - 0.5)
end

local function safe_max_hit(v)
    if type(v) ~= "number" or v ~= v then
        return 0
    end
    if v == math.huge or v > 1e9 then
        return 1e9
    end
    if v < 0 then
        return 0
    end
    return v
end

local function round_n(v, dec)
    v = safe_num(v, 0)
    local mult = 10 ^ (dec or 1)
    return math.floor(v * mult + 0.5) / mult
end

local function get_trade_helpers()
    if not ARC_BRIDGE.state.tradeHelpers then
        ARC_BRIDGE.state.tradeHelpers = LoadModule("Classes/TradeHelpers")
    end
    return ARC_BRIDGE.state.tradeHelpers
end

local function load_query_mods()
    if not ARC_BRIDGE.state.queryMods then
        ARC_BRIDGE.state.queryMods = LoadModule("Data/QueryMods")
    end
    return ARC_BRIDGE.state.queryMods
end

local function normalize_slot_name(slot)
    local s = opt_str(slot)
    if not s then return nil end
    local lower = s:lower()
    local map = {
        ["weapon"] = "Weapon 1",
        ["weapon1"] = "Weapon 1",
        ["weapon 1"] = "Weapon 1",
        ["mainhand"] = "Weapon 1",
        ["crossbow"] = "Weapon 1",
        ["weapon2"] = "Weapon 2",
        ["weapon 2"] = "Weapon 2",
        ["offhand"] = "Weapon 2",
        ["shield"] = "Weapon 2",
        ["quiver"] = "Weapon 2",
        ["focus"] = "Weapon 2",
        ["buckler"] = "Weapon 2",
        ["weapon1swap"] = "Weapon 1 Swap",
        ["weapon 1 swap"] = "Weapon 1 Swap",
        ["weapon2swap"] = "Weapon 2 Swap",
        ["weapon 2 swap"] = "Weapon 2 Swap",
        ["weapon1set3"] = "Weapon 1 Set 3",
        ["weapon 1 set 3"] = "Weapon 1 Set 3",
        ["weapon2set3"] = "Weapon 2 Set 3",
        ["weapon 2 set 3"] = "Weapon 2 Set 3",
        ["helmet"] = "Helmet",
        ["helm"] = "Helmet",
        ["body armour"] = "Body Armour",
        ["bodyarmour"] = "Body Armour",
        ["body"] = "Body Armour",
        ["chest"] = "Body Armour",
        ["gloves"] = "Gloves",
        ["boots"] = "Boots",
        ["amulet"] = "Amulet",
        ["ring"] = "Ring 1",
        ["ring1"] = "Ring 1",
        ["ring 1"] = "Ring 1",
        ["ring2"] = "Ring 2",
        ["ring 2"] = "Ring 2",
        ["ring3"] = "Ring 3",
        ["ring 3"] = "Ring 3",
        ["belt"] = "Belt",
        ["flask"] = "Flask 1",
        ["flask1"] = "Flask 1",
        ["flask 1"] = "Flask 1",
        ["flask2"] = "Flask 2",
        ["flask 2"] = "Flask 2",
        ["charm"] = "Charm 1",
        ["charms"] = "Charm 1",
        ["charm1"] = "Charm 1",
        ["charm 1"] = "Charm 1",
        ["charm2"] = "Charm 2",
        ["charm 2"] = "Charm 2",
        ["charm3"] = "Charm 3",
        ["charm 3"] = "Charm 3",
        ["charm4"] = "Charm 4",
        ["charm 4"] = "Charm 4",
        ["charm5"] = "Charm 5",
        ["charm 5"] = "Charm 5",
        ["charm6"] = "Charm 6",
        ["charm 6"] = "Charm 6",
        ["arm1"] = "Arm 1",
        ["arm 1"] = "Arm 1",
        ["arm2"] = "Arm 2",
        ["arm 2"] = "Arm 2",
        ["leg1"] = "Leg 1",
        ["leg 1"] = "Leg 1",
        ["leg2"] = "Leg 2",
        ["leg 2"] = "Leg 2",
        ["prospero's coin 1"] = "Prospero's Coin 1",
        ["prosperos coin 1"] = "Prospero's Coin 1",
        ["coin 1"] = "Prospero's Coin 1",
        ["prospero's coin 2"] = "Prospero's Coin 2",
        ["prosperos coin 2"] = "Prospero's Coin 2",
        ["coin 2"] = "Prospero's Coin 2",
    }
    return map[lower] or s
end

local function normalize_attr_name(attr)
    local s = opt_str(attr)
    if not s then return nil end
    local lo = s:lower()
    if lo == "str" or lo == "strength" then return "Strength" end
    if lo == "dex" or lo == "dexterity" then return "Dexterity" end
    if lo == "int" or lo == "intel" or lo == "intelligence" then return "Intelligence" end
    return s
end

local function resolve_class_ids(spec, className, ascName)
    local cTarget = (opt_str(className) or ""):lower()
    local aTarget = (opt_str(ascName) or ""):lower()
    local foundClass, foundAsc = nil, 0

    if cTarget ~= "" then
        for cid, c in pairs(spec.tree.classes) do
            if c.name and c.name:lower() == cTarget then
                foundClass = cid
                if aTarget ~= "" then
                    for aid, a in pairs(c.classes or {}) do
                        if (a.name and a.name:lower() == aTarget) or (a.internalId and a.internalId:lower() == aTarget) then
                            foundAsc = aid
                            break
                        end
                    end
                end
                break
            end
        end
    end

    -- Allow resolving parent class from ascendancy name (whether passed as className or ascName)
    if not foundClass and (cTarget ~= "" or aTarget ~= "") then
        local probeAsc = (aTarget ~= "") and aTarget or cTarget
        for cid, c in pairs(spec.tree.classes) do
            for aid, a in pairs(c.classes or {}) do
                if (a.name and a.name:lower() == probeAsc) or (a.internalId and a.internalId:lower() == probeAsc) then
                    foundClass = cid
                    foundAsc = aid
                    break
                end
            end
            if foundClass then break end
        end
    end

    -- Safe guard only when PoB2 requires a valid numeric classId for ResetNodes / SelectClass
    if not foundClass then
        local firstValid = nil
        for cid, _ in pairs(spec.tree.classes) do
            if type(cid) == "number" and (firstValid == nil or cid < firstValid) then
                firstValid = cid
            end
        end
        foundClass = firstValid
    end
    return foundClass or 0, foundAsc or 0
end

local function pob_floor(v, dec)
    if type(floor) == "function" then
        return floor(v, dec)
    end
    if dec then
        local mult = 10 ^ dec
        return math.floor(v * mult + 0.0001) / mult
    end
    return math.floor(v)
end

local function pob_round(v, dec)
    if type(round) == "function" then
        return round(v, dec)
    end
    if dec then
        local mult = 10 ^ dec
        return math.floor(v * mult + 0.5) / mult
    end
    return math.floor(v + 0.5)
end

-- v6.0 Deliverable 1: Reconstruct real per-shot Mana cost & Mana/sec sustain for Crossbow skills
-- wiped by upstream PoB2 CalcOffence.lua:1438 & 6724 (RapidShotPlayer, ShockburstShardsPlayer, etc.).
local function compute_real_mana_sustain(env, output)
    output = output or {}
    local speed = safe_num(output.Speed, 0)
    local manaCost = safe_num(output.ManaCost, 0)
    local manaCostPerSec = safe_num(output.ManaPerSecondCost, 0)
    local esCostPerSec = safe_num(output.ESPerSecondCost, 0)
    local ebProtectsMana = (output.EnergyShieldProtectsMana == true)
        or (env and env.modDB and env.modDB:Flag(nil, "EnergyShieldProtectsMana") == true)
        or false

    local activeSkill = env and env.player and env.player.mainSkill
    if activeSkill and activeSkill.activeEffect and activeSkill.activeEffect.grantedEffect then
        local ge = activeSkill.activeEffect.grantedEffect
        local skillModList = activeSkill.skillModList
        local skillCfg = activeSkill.skillCfg
        local skillTypes = activeSkill.skillTypes or {}
        if skillModList and skillCfg and skillModList:Flag(skillCfg, "EnergyShieldProtectsMana") then
            ebProtectsMana = true
        end
        local isCrossbowShot = (SkillType and skillTypes[SkillType.CrossbowSkill] == true)
            and not ((SkillType and skillTypes[SkillType.Grenade] == true)
                or (SkillType and skillTypes[SkillType.CrossbowAmmoSkill] == true))
        local effLevel = activeSkill.activeEffect.level or 1
        local intactLevel = ge.levels and (ge.levels[effLevel] or ge.levels[#ge.levels])
        local intactMana = intactLevel and intactLevel.cost and opt_num(intactLevel.cost.Mana)

        local isNamedPerShotXbow = (ge.id == "RapidShotPlayer" or ge.id == "ShockburstShardsPlayer")
        local spellCostES = (SkillType and skillTypes[SkillType.Spell] == true)
            and skillModList and skillCfg
            and (skillModList:Flag(skillCfg, "SpellCostESInsteadOfMana") == true)
        local needsReconstruct = (isCrossbowShot or isNamedPerShotXbow)
            and intactMana and intactMana > 0
            and skillModList and skillCfg
            and not skillModList:Flag(skillCfg, "HasNoCost")
            and not skillModList:Flag(skillCfg, "CostLifeInsteadOfMana")
            and not spellCostES

        if needsReconstruct then
            local divisor = (data and data.costs and data.costs.Mana and data.costs.Mana.Divisor) or 1
            local skillCost = skillModList:Override(skillCfg, "BaseManaCostOverride") or intactMana
            local baseCost = pob_round(skillCost / divisor, 2)
            baseCost = baseCost + skillModList:Sum("BASE", skillCfg, "ManaCostBase")
            local baseCostNoMult = skillModList:Sum("BASE", skillCfg, "ManaCostNoMult") or 0
            local flatCost = skillModList:Sum("BASE", skillCfg, "ManaCost", "Cost")
            local mult = pob_floor(skillModList:More(skillCfg, "SupportManaMultiplier"), 4)
            local finalBase = math.floor(baseCost * mult + baseCostNoMult)

            local inc = skillModList:Sum("INC", skillCfg, "ManaCost", "Cost")
            local moreType = skillModList:More(skillCfg, "ManaCost")
            local moreCost = skillModList:More(skillCfg, "Cost")
            local costEfficiency = calcLib and calcLib.mod
                and calcLib.mod(skillModList, skillCfg, "ManaCostEfficiency", "CostEfficiency")
                or 1
            if costEfficiency <= 0 then costEfficiency = 1 end

            local c = finalBase
            if inc < 0 then
                c = math.max(0, math.ceil((1 + inc / 100) * c))
            else
                c = math.max(0, math.floor((1 + inc / 100) * c))
            end
            if moreType < 1 then
                c = math.max(0, math.ceil(moreType * c))
            else
                c = math.max(0, math.floor(moreType * c))
            end
            if moreCost < 1 then
                c = math.max(0, math.ceil(moreCost * c))
            else
                c = math.max(0, math.floor(moreCost * c))
            end
            c = math.max(0, c / costEfficiency)
            c = pob_round(c)
            c = math.max(0, c + flatCost)

            local hybridLifeCost = math.min(skillModList:Sum("BASE", skillCfg, "HybridManaAndLifeCost_Life"), 100) / 100
            if hybridLifeCost > 0 then
                c = math.max(0, math.floor((1 - hybridLifeCost) * c))
            end

            manaCost = c
            if not ebProtectsMana and esCostPerSec <= 0 then
                manaCostPerSec = manaCost * speed
            end
        elseif (isCrossbowShot or isNamedPerShotXbow) and manaCost > 0 then
            if not ebProtectsMana and esCostPerSec <= 0 then
                manaCostPerSec = manaCost * speed
            end
        end
    end

    if manaCostPerSec <= 0 and manaCost > 0 and speed > 0 and not ebProtectsMana and esCostPerSec <= 0 then
        manaCostPerSec = manaCost * speed
    end

    local manaRegen = safe_num(output.ManaRegenRecovery or output.ManaRegen, 0)
    local manaLeech = safe_num(output.ManaLeechGainRate, 0)
    local bossManaRecovery = manaRegen + manaLeech
    local manaSustainNet = bossManaRecovery - manaCostPerSec

    return {
        manaCost = round_n(manaCost, 1),
        manaCostPerSec = round_n(manaCostPerSec, 1),
        bossManaRecovery = round_n(bossManaRecovery, 1),
        manaSustainNet = round_n(manaSustainNet, 1),
    }
end

-- v7.2: Strict Spirit reservation check honoring PoE 2 1.0 reservationMultiplier ONLY
-- (NEVER falling back to manaMultiplier!), sibling sub-skill supports, Blasphemy, Enduring Legacy,
-- Companion/Spectre reservations, and multi-count Minion/Ancestral Bond Totem flat Spirit reservations.
local function compute_strict_spirit_reservation(env, output)
    output = output or {}
    local spiritTotal = safe_num(output.Spirit, 0)
    local spiritTotalInt = math.floor(spiritTotal + 0.5)
    local actor = env and env.player
    if not actor or not actor.activeSkillList then
        local unres = safe_num(output.SpiritUnreserved, spiritTotal)
        local unresInt = math.floor(unres + 0.5)
        local resInt = math.max(0, spiritTotalInt - unresInt)
        return {
            spiritReservedStrict = resInt,
            spiritUnreservedStrict = unresInt,
            spiritHeadroomWarning = (unresInt < 0)
                and string.format("Spirit overcap: %d/%d (%d unreserved)", resInt, spiritTotalInt, unresInt)
                or nil,
        }
    end

    local modDB = actor.modDB
    local calcsMod = (env and env.build and env.build.calcsTab and env.build.calcsTab.calcs)
        or (build and build.calcsTab and build.calcsTab.calcs)
        or calcs
    local totalReservedFlat = modDB and modDB:Sum("BASE", nil, "ExtraSpiritReserved") or 0
    local totalReservedPct = 0
    local hiddenMultDetails = {}

    for _, activeSkill in ipairs(actor.activeSkillList) do
        local activeInWeaponSet = (activeSkill.actor == actor)
            or (activeSkill.skillData and activeSkill.skillData.reservesInAllWeaponSets)
        local isTotemAndAncestralBond = SkillType and activeSkill.skillTypes
            and activeSkill.skillTypes[SkillType.SummonsTotem]
            and modDB and modDB:Flag(nil, "AncestralBond")
        local hasReservation = SkillType and activeSkill.skillTypes and (
            ((activeSkill.skillTypes[SkillType.HasReservation]
                or (activeSkill.skillData and activeSkill.skillData.SupportedByAutoexertion))
                and not activeSkill.skillTypes[SkillType.ReservationBecomesCost])
            or isTotemAndAncestralBond
        )

        if activeInWeaponSet and hasReservation then
            local skillModList = activeSkill.skillModList
            local skillCfg = activeSkill.skillCfg
            local ge = activeSkill.activeEffect and activeSkill.activeEffect.grantedEffect
            local geLevel = activeSkill.activeEffect and activeSkill.activeEffect.grantedEffectLevel
            local baseFlat = (activeSkill.skillData and activeSkill.skillData.spiritReservationFlat)
                or (geLevel and geLevel.spiritReservationFlat)
                or 0
            local basePercent = (activeSkill.skillData and activeSkill.skillData.spiritReservationPercent)
                or (geLevel and geLevel.spiritReservationPercent)
                or 0
            -- Mirror CalcDefence.lua:205-216 for Companion / Spectre minion reservations
            if activeSkill.minion and activeSkill.minion.minionData then
                local skNameStr = (skillCfg and skillCfg.skillName) or ""
                if skNameStr:match("^Companion:") and basePercent == 0 and activeSkill.minion.minionData.companionReservation then
                    basePercent = activeSkill.minion.minionData.companionReservation
                elseif skNameStr:match("^Spectre:") and baseFlat == 0 and activeSkill.minion.minionData.spectreReservation then
                    baseFlat = activeSkill.minion.minionData.spectreReservation
                end
            end
            if skillModList:Flag(skillCfg, "ManaCostGainAsReservation") and geLevel and geLevel.cost then
                baseFlat = skillModList:Sum("BASE", skillCfg, "ManaCostBase") + (geLevel.cost.Mana or 0)
            end

            if activeSkill.skillTypes[SkillType.IsBlasphemy]
                and activeSkill.activeEffect and activeSkill.activeEffect.srcInstance
                and activeSkill.activeEffect.srcInstance.supportEffect
                and activeSkill.activeEffect.srcInstance.supportEffect.isSupporting
            then
                local instances = 0
                for _ in pairs(activeSkill.activeEffect.srcInstance.supportEffect.isSupporting) do
                    instances = instances + 1
                end
                baseFlat = baseFlat + ((activeSkill.skillData and activeSkill.skillData.blasphemyReservationFlatSpirit) or 0) * instances
            end

            -- PoE 2 1.0: Handle Enduring Legacy (60 base Spirit per socketed Banner) alongside Blasphemy
            local perBannerSpirit = activeSkill.skillData and activeSkill.skillData.enduringLegacyReservationFlatSpirit
            if not perBannerSpirit and ge and type(ge.statSets) == "table" then
                for _, ss in ipairs(ge.statSets) do
                    if type(ss) == "table" and type(ss.constantStats) == "table" then
                        for _, cs in ipairs(ss.constantStats) do
                            if type(cs) == "table" and cs[1] == "enduring_legacy_base_spirit_reservation_per_socketed_banner" and tonumber(cs[2]) then
                                perBannerSpirit = tonumber(cs[2])
                                break
                            end
                        end
                    end
                    if perBannerSpirit then break end
                end
            end
            if perBannerSpirit and perBannerSpirit > 0 then
                local bannerInstances = 0
                local supEff = activeSkill.activeEffect and activeSkill.activeEffect.srcInstance
                    and activeSkill.activeEffect.srcInstance.supportEffect
                if supEff and type(supEff.isSupporting) == "table" then
                    for _ in pairs(supEff.isSupporting) do
                        bannerInstances = bannerInstances + 1
                    end
                elseif activeSkill.socketGroup and type(activeSkill.socketGroup.gemList) == "table" then
                    for _, gm in ipairs(activeSkill.socketGroup.gemList) do
                        local gge = gm and gm.enabled ~= false and gm.gemData and gm.gemData.grantedEffect
                        if gge and gge.skillTypes and SkillType and gge.skillTypes[SkillType.Banner] then
                            bannerInstances = bannerInstances + 1
                        end
                    end
                end
                baseFlat = baseFlat + perBannerSpirit * bannerInstances
            end

            local spiritToLife = skillModList:Sum("BASE", skillCfg, "LifeReservePercentPerSpirit")
            if spiritToLife > 0 then
                baseFlat = 0
                basePercent = 0
            end

            -- Iterate activeSkill.effectList AND any sibling sub-skills from the same gem/socketGroup
            -- checking ONLY reservationMultiplier (NEVER manaMultiplier!) and spiritReservationFlat.
            local supportMult = 1.0
            local supportFlat = 0
            local activeResMult = geLevel and geLevel.reservationMultiplier
            if activeResMult and activeResMult ~= 0 then
                supportMult = supportMult * (1 + activeResMult / 100)
            end
            local seenSupport = {}
            local function collect_supports(skillObj)
                for _, eff in ipairs((skillObj and skillObj.effectList) or {}) do
                    if eff and eff.grantedEffect and eff.grantedEffect.support then
                        local sKey = eff.srcInstance or eff.grantedEffect.id or eff
                        if not seenSupport[sKey] then
                            seenSupport[sKey] = true
                            local lvl = eff.grantedEffect.levels and eff.grantedEffect.levels[eff.level]
                            if lvl then
                                local mPct = lvl.reservationMultiplier
                                if mPct and mPct ~= 0 then
                                    supportMult = supportMult * (1 + mPct / 100)
                                end
                                if lvl.spiritReservationFlat and lvl.spiritReservationFlat ~= 0 then
                                    supportFlat = supportFlat + lvl.spiritReservationFlat
                                end
                            end
                        end
                    end
                end
            end
            collect_supports(activeSkill)
            local myGroup = activeSkill.socketGroup
            local mySrc = activeSkill.activeEffect and activeSkill.activeEffect.srcInstance
            if myGroup and mySrc then
                for _, otherSkill in ipairs(actor.activeSkillList) do
                    if otherSkill ~= activeSkill
                        and otherSkill.socketGroup == myGroup
                        and otherSkill.activeEffect
                        and otherSkill.activeEffect.srcInstance == mySrc
                    then
                        collect_supports(otherSkill)
                    end
                end
            end
            if spiritToLife > 0 then
                supportFlat = 0
            else
                local modExtraSpirit = skillModList:Sum("BASE", skillCfg, "ExtraSpirit")
                if modExtraSpirit > supportFlat then
                    supportFlat = modExtraSpirit
                end
            end
            supportMult = pob_floor(supportMult, 4)

            local more = skillModList:More(skillCfg, "SpiritReserved", "Reserved")
            local inc = skillModList:Sum("INC", skillCfg, "SpiritReserved", "Reserved")
            local efficiency = math.max(skillModList:Sum("INC", skillCfg, "SpiritReservationEfficiency", "ReservationEfficiency"), -100)
            local efficiencyMore = skillModList:More(skillCfg, "SpiritReservationEfficiency", "ReservationEfficiency")
            local scaleFactor = 0
            if more > 0 and inc > -100 and efficiencyMore > 0 then
                scaleFactor = ((100 + inc) / 100) * more / (1 + efficiency / 100) / efficiencyMore
            end

            local reservedFlat = 0
            if activeSkill.skillData and activeSkill.skillData.SpiritReservationFlatForced then
                reservedFlat = activeSkill.skillData.SpiritReservationFlatForced
            else
                local rawFlat = (baseFlat + supportFlat) * supportMult
                if rawFlat ~= 0 and scaleFactor > 0 then
                    reservedFlat = math.max(pob_round(rawFlat * scaleFactor, 0), 0)
                end
            end

            local reservedPct = 0
            if activeSkill.skillData and activeSkill.skillData.SpiritReservationPercentForced then
                reservedPct = activeSkill.skillData.SpiritReservationPercentForced
            else
                local rawPct = basePercent * supportMult
                if rawPct ~= 0 and scaleFactor > 0 then
                    reservedPct = math.max(pob_round(rawPct * scaleFactor, 2), 0)
                end
            end

            -- Mirror CalcDefence.lua:286-291 for multi-count Minion / Ancestral Bond Totem flat Spirit reservations
            local countMult = 1
            if (SkillType and activeSkill.skillTypes and activeSkill.skillTypes[SkillType.MultipleReservation]) or isTotemAndAncestralBond then
                local activeSkillCount = (calcsMod and type(calcsMod.getActiveSkillCount) == "function")
                    and (calcsMod.getActiveSkillCount(activeSkill) or 1)
                    or 1
                local minionFreeSpiritCount = skillModList:Sum("BASE", skillCfg, "MinionFreeSpiritCount") or 0
                countMult = math.max(activeSkillCount - minionFreeSpiritCount, 0)
                reservedFlat = reservedFlat * countMult
            end

            totalReservedFlat = totalReservedFlat + reservedFlat
            totalReservedPct = totalReservedPct + reservedPct

            if supportMult > 1.0001 and baseFlat > 0 and countMult > 0 then
                local extraFromMult = math.max(0, pob_round(baseFlat * (supportMult - 1.0) * scaleFactor, 0)) * countMult
                if extraFromMult > 0 then
                    local skName = (activeSkill.activeEffect and activeSkill.activeEffect.grantedEffect and activeSkill.activeEffect.grantedEffect.name) or "Spirit Buff"
                    hiddenMultDetails[#hiddenMultDetails + 1] = string.format("%s (+%d from %.0f%% mult)", skName, extraFromMult, supportMult * 100)
                end
            end
        end
    end

    local totalReserved = totalReservedFlat
    if totalReservedPct > 0 and spiritTotal > 0 then
        -- Match CalcDefence.lua:341 (math.ceil for percent Spirit reservations)
        totalReserved = totalReserved + math.ceil(spiritTotal * totalReservedPct / 100)
    end
    local spiritReservedStrict = math.floor(totalReserved + 0.5)
    local spiritUnreservedStrict = spiritTotalInt - spiritReservedStrict

    local warning = nil
    if spiritUnreservedStrict < 0 then
        if #hiddenMultDetails > 0 then
            warning = string.format(
                "Spirit overcap: %d/%d (%d unreserved; %s)",
                spiritReservedStrict,
                spiritTotalInt,
                spiritUnreservedStrict,
                table.concat(hiddenMultDetails, ", ")
            )
        else
            warning = string.format(
                "Spirit overcap: %d/%d (%d unreserved)",
                spiritReservedStrict,
                spiritTotalInt,
                spiritUnreservedStrict
            )
        end
    elseif #hiddenMultDetails > 0 and spiritUnreservedStrict <= 5 then
        warning = string.format(
            "Tight Spirit headroom: %d/%d (%d left; %s)",
            spiritReservedStrict,
            spiritTotalInt,
            spiritUnreservedStrict,
            table.concat(hiddenMultDetails, ", ")
        )
    end

    return {
        spiritReservedStrict = spiritReservedStrict,
        spiritUnreservedStrict = spiritUnreservedStrict,
        spiritHeadroomWarning = warning,
    }
end

-- CalcOffence.lua:6941 omits TotalDotDPS from CombinedDPS on showAverage skills (e.g. Hammer of the Gods,
-- Snipe, Flameblast, Plasma Blast). Preserve DoT scaling cleanly without mixing un-culled DPS into per-hit damage!
local function resolve_show_avg_combined_dps(o, statSrc, combinedDps, totalDps, env)
    statSrc = statSrc or o or {}
    local totalDotDpsVal = safe_num(statSrc.TotalDotDPS, safe_num(o and o.TotalDotDPS, 0))
    local avgHitVal = safe_num(statSrc.AverageDamage, safe_num(o and o.AverageDamage, 0))
    local cullM = math.max(1.0, safe_num(statSrc.CullMultiplier, safe_num(o and o.CullMultiplier, 1.0)))
    local resM = safe_num(statSrc.ReservationDpsMultiplier, safe_num(o and o.ReservationDpsMultiplier, 1.0))
    if resM <= 0 then resM = 1.0 end

    local isShowAvg = false
    if env and env.player and env.player.mainSkill then
        local ms = env.player.mainSkill
        if (ms.skillData and ms.skillData.showAverage) or (ms.skillFlags and ms.skillFlags.showAverage) then
            isShowAvg = true
        end
    elseif totalDotDpsVal > 0 and combinedDps > 0 and avgHitVal > 0 then
        local avgScaled = avgHitVal * cullM * resM
        local withDotScaled = (totalDps + totalDotDpsVal) * cullM * resM
        if math.abs(combinedDps - avgScaled) < math.max(1.0, avgScaled * 0.01)
            and math.abs(combinedDps - withDotScaled) > math.max(1.0, totalDotDpsVal * 0.5)
        then
            isShowAvg = true
        end
    end

    if isShowAvg and totalDotDpsVal > 0 then
        local avgHitWithCull = (combinedDps > 0) and combinedDps or (avgHitVal * cullM * resM)
        local totalDotWithCull = totalDotDpsVal * cullM * resM
        combinedDps = math.max(avgHitWithCull, totalDotWithCull)
    elseif combinedDps <= 0 and totalDotDpsVal > 0 then
        combinedDps = totalDotDpsVal * cullM * resM
    end
    return combinedDps, totalDotDpsVal, avgHitVal, isShowAvg
end

local function extract_output_metrics(o, env)
    o = o or {}
    local effectiveEnv = (env == false) and nil or (env or ARC_BRIDGE.state.mainEnv)
    local physMax = safe_max_hit(o.PhysicalMaximumHitTaken)
    local fireMax = safe_max_hit(o.FireMaximumHitTaken)
    local coldMax = safe_max_hit(o.ColdMaximumHitTaken)
    local lightMax = safe_max_hit(o.LightningMaximumHitTaken)
    local chaosMax = safe_max_hit(o.ChaosMaximumHitTaken)

    local hits = {
        { kind = "Physical", val = physMax },
        { kind = "Fire", val = fireMax },
        { kind = "Cold", val = coldMax },
        { kind = "Lightning", val = lightMax },
        { kind = "Chaos", val = chaosMax },
    }
    local worstKind = "Physical"
    local worstVal = physMax
    for _, h in ipairs(hits) do
        if h.val < worstVal then
            worstVal = h.val
            worstKind = h.kind
        end
    end

    local totalDps = safe_num(o.TotalDPS, 0)
    local combinedDps = safe_num(o.CombinedDPS, totalDps)
    local fullDps = safe_num(o.FullDPS, combinedDps)
    local isMinionDps = false
    -- PoB2 writes Minion DPS under o.Minion (CalcPerform.lua:1441).
    if type(o.Minion) == "table" then
        local mTotal = safe_num(o.Minion.TotalDPS, 0)
        local mComb = safe_num(o.Minion.CombinedDPS, mTotal)
        if mComb <= 0 and mTotal > 0 then mComb = mTotal end
        local mFull = safe_num(o.Minion.FullDPS, mComb)
        if mComb > 0 then
            local mainSkillIsMinion = false
            if effectiveEnv and effectiveEnv.player and effectiveEnv.player.mainSkill
                and effectiveEnv.player.mainSkill.minion then
                mainSkillIsMinion = true
            end
            if mainSkillIsMinion or combinedDps <= 0 or (env == false and mComb > combinedDps) then
                totalDps = (mTotal > 0) and mTotal or mComb
                combinedDps = mComb
                if mFull > fullDps then fullDps = mFull end
                isMinionDps = true
            end
        end
    end
    if combinedDps <= 0 and totalDps > 0 then combinedDps = totalDps end
    if fullDps <= 0 then fullDps = combinedDps end

    local effMs = safe_num(o.EffectiveMovementSpeedMod, 1.0)
    local moveSpeedPct = round_n((effMs - 1.0) * 100.0, 1)
    local spiritTotal = safe_num(o.Spirit, 0)
    local spiritUnres = safe_num(o.SpiritUnreserved, spiritTotal)
    local totalEhp = round_n(safe_max_hit(o.TotalEHP), 1)

    local manaSustain = compute_real_mana_sustain(effectiveEnv, o)
    local spiritStrict = compute_strict_spirit_reservation(effectiveEnv, o)

    -- v7.0: 4 backwards-compatible Waystone Danger metrics
    local blockChance = round_n(safe_num(o.BlockChance, 0), 1)
    local esRechargeRate = round_n(safe_num(o.EnergyShieldRecharge, 0), 1)

    local eleDpsShare = 0
    local fShare, cShare, lShare, eleShareRaw = 0, 0, 0, 0
    do
        local function read_hit_components(t)
            if type(t) ~= "table" then return 0, 0, 0, 0, 0, 0 end
            local physH = math.max(0, safe_num(t.PhysicalHitAverage, 0))
            local fireH = math.max(0, safe_num(t.FireHitAverage, 0))
            local coldH = math.max(0, safe_num(t.ColdHitAverage, 0))
            local lightH = math.max(0, safe_num(t.LightningHitAverage, 0))
            local chaosH = math.max(0, safe_num(t.ChaosHitAverage, 0))
            local totH = physH + fireH + coldH + lightH + chaosH
            if totH <= 0 then
                physH = math.max(0, (safe_num(t.PhysicalMin, 0) + safe_num(t.PhysicalMax, 0)) * 0.5)
                fireH = math.max(0, (safe_num(t.FireMin, 0) + safe_num(t.FireMax, 0)) * 0.5)
                coldH = math.max(0, (safe_num(t.ColdMin, 0) + safe_num(t.ColdMax, 0)) * 0.5)
                lightH = math.max(0, (safe_num(t.LightningMin, 0) + safe_num(t.LightningMax, 0)) * 0.5)
                chaosH = math.max(0, (safe_num(t.ChaosMin, 0) + safe_num(t.ChaosMax, 0)) * 0.5)
                totH = physH + fireH + coldH + lightH + chaosH
            end
            return physH, fireH, coldH, lightH, chaosH, totH
        end

        local function read_dot_components(t)
            if type(t) ~= "table" then return 0, 0, 0, 0, 0 end
            -- Generic skill DoT (FireDot/ColdDot/LightningDot/PhysicalDot/ChaosDot) scaled to TotalDot when stacking
            local fDot = math.max(0, safe_num(t.FireDot, 0))
            local cDot = math.max(0, safe_num(t.ColdDot, 0))
            local lDot = math.max(0, safe_num(t.LightningDot, 0))
            local pDot = math.max(0, safe_num(t.PhysicalDot, 0))
            local chDot = math.max(0, safe_num(t.ChaosDot, 0))
            local totalDot = math.max(0, safe_num(t.TotalDot, 0))
            local dotInst = math.max(0, safe_num(t.TotalDotInstance, 0))
            local genSum = fDot + cDot + lDot + pDot + chDot
            if totalDot > 0 and genSum > 0 then
                local denom = (dotInst > 0) and dotInst or genSum
                local scale = totalDot / denom
                fDot = fDot * scale
                cDot = cDot * scale
                lDot = lDot * scale
                pDot = pDot * scale
                chDot = chDot * scale
            elseif totalDot <= 0 then
                -- BurningGround/CausticGround skills set TotalDot = 0 and move damage to BurningGroundDPS/CausticGroundDPS
                fDot, cDot, lDot, pDot, chDot = 0, 0, 0, 0, 0
            end

            local igniteDps = math.max(0, safe_num(t.TotalIgniteDPS, safe_num(t.IgniteDPS, 0)))
            local burnGroundDps = math.max(0, safe_num(t.BurningGroundDPS, 0))
            local bleedDps = math.max(0, safe_num(t.TotalBleedDPS, safe_num(t.BleedDPS, 0)))
            local poisonDps = math.max(0, safe_num(t.TotalPoisonDPS, safe_num(t.PoisonDPS, 0)))
            local causticDps = math.max(0, safe_num(t.CausticGroundDPS, 0))
            local decayDps = math.max(0, safe_num(t.DecayDPS, 0))

            local fireDotTot = fDot + igniteDps + burnGroundDps
            local coldDotTot = cDot
            local lightDotTot = lDot
            local physDotTot = pDot + bleedDps
            local chaosDotTot = chDot + poisonDps + causticDps + decayDps
            return physDotTot, fireDotTot, coldDotTot, lightDotTot, chaosDotTot
        end

        -- Spells populate top-level `o`; Attacks populate `o.MainHand` (+ `o.OffHand` for DW); Minions populate `o.Minion`
        local srcRoot = o
        local physH, fireH, coldH, lightH, chaosH, totH = read_hit_components(o)
        if totH <= 0 then
            local p1, f1, c1, l1, ch1, t1 = read_hit_components(o.MainHand)
            local p2, f2, c2, l2, ch2, t2 = read_hit_components(o.OffHand)
            physH, fireH, coldH, lightH, chaosH, totH = p1 + p2, f1 + f2, c1 + c2, l1 + l2, ch1 + ch2, t1 + t2
        end
        if totH <= 0 and type(o.Minion) == "table" then
            srcRoot = o.Minion
            physH, fireH, coldH, lightH, chaosH, totH = read_hit_components(o.Minion)
            if totH <= 0 then
                local p1, f1, c1, l1, ch1, t1 = read_hit_components(o.Minion.MainHand)
                local p2, f2, c2, l2, ch2, t2 = read_hit_components(o.Minion.OffHand)
                physH, fireH, coldH, lightH, chaosH, totH = p1 + p2, f1 + f2, c1 + c2, l1 + l2, ch1 + ch2, t1 + t2
            end
        end

        local physD, fireD, coldD, lightD, chaosD = read_dot_components(srcRoot)
        local dotTot = physD + fireD + coldD + lightD + chaosD
        if dotTot <= 0 and srcRoot ~= o then
            physD, fireD, coldD, lightD, chaosD = read_dot_components(o)
            dotTot = physD + fireD + coldD + lightD + chaosD
        elseif dotTot <= 0 and type(o.Minion) == "table" then
            physD, fireD, coldD, lightD, chaosD = read_dot_components(o.Minion)
            dotTot = physD + fireD + coldD + lightD + chaosD
        end

        -- Convert hit averages into DPS units when combining with per-second DoT DPS
        local hitDps = math.max(0, safe_num(srcRoot.TotalDPS, safe_num(o.TotalDPS, 0)))
        local physHitDps, fireHitDps, coldHitDps, lightHitDps, chaosHitDps = 0, 0, 0, 0, 0
        if totH > 0 then
            if hitDps > 0 then
                local inv = hitDps / totH
                physHitDps = physH * inv
                fireHitDps = fireH * inv
                coldHitDps = coldH * inv
                lightHitDps = lightH * inv
                chaosHitDps = chaosH * inv
            elseif dotTot <= 0 then
                physHitDps, fireHitDps, coldHitDps, lightHitDps, chaosHitDps = physH, fireH, coldH, lightH, chaosH
            else
                local spd = math.max(1.0, safe_num(srcRoot.Speed, safe_num(o.Speed, 1.0)))
                physHitDps = physH * spd
                fireHitDps = fireH * spd
                coldHitDps = coldH * spd
                lightHitDps = lightH * spd
                chaosHitDps = chaosH * spd
            end
        end

        local fireTot = fireHitDps + fireD
        local coldTot = coldHitDps + coldD
        local lightTot = lightHitDps + lightD
        local physTot = physHitDps + physD
        local chaosTot = chaosHitDps + chaosD
        local eleTot = fireTot + coldTot + lightTot
        local grandTot = eleTot + physTot + chaosTot

        if grandTot > 0 then
            fShare = fireTot / grandTot
            cShare = coldTot / grandTot
            lShare = lightTot / grandTot
            eleShareRaw = eleTot / grandTot
            if eleShareRaw < 0 then eleShareRaw = 0 elseif eleShareRaw > 1 then eleShareRaw = 1 end
            eleDpsShare = round_n(eleShareRaw, 4)
        end
    end

    -- Element-weighted penetration so stray off-element pen never mis-scores Monster Ele Res
    local elePenMax = 0
    do
        local fp, cp, lp = 0, 0, 0
        local gotSml = false
        local ignoreEleRes = false
        pcall(function()
            local ms = effectiveEnv and effectiveEnv.player and effectiveEnv.player.mainSkill
            if ms and ms.skillModList and type(ms.skillModList.Sum) == "function" then
                local sml = ms.skillModList
                local scfg = ms.skillCfg
                fp = math.max(0, safe_num(sml:Sum("BASE", scfg, "FirePenetration", "ElementalPenetration"), 0))
                cp = math.max(0, safe_num(sml:Sum("BASE", scfg, "ColdPenetration", "ElementalPenetration"), 0))
                lp = math.max(0, safe_num(sml:Sum("BASE", scfg, "LightningPenetration", "ElementalPenetration"), 0))
                if type(sml.Flag) == "function" and sml:Flag(scfg, "IgnoreNonNegativeEleRes") then
                    ignoreEleRes = true
                elseif effectiveEnv.player.modDB and type(effectiveEnv.player.modDB.Flag) == "function"
                    and effectiveEnv.player.modDB:Flag(scfg, "IgnoreNonNegativeEleRes") then
                    ignoreEleRes = true
                end
                gotSml = true
            end
        end)
        if not gotSml then
            local ep = math.max(0, safe_num(o.ElementalPenetration, 0))
            fp = math.max(0, safe_num(o.FirePenetration, 0) + ep)
            cp = math.max(0, safe_num(o.ColdPenetration, 0) + ep)
            lp = math.max(0, safe_num(o.LightningPenetration, 0) + ep)
        end
        if ignoreEleRes then
            fp = math.max(fp, 100)
            cp = math.max(cp, 100)
            lp = math.max(lp, 100)
        end
        if eleShareRaw > 0.0001 then
            elePenMax = (fShare * fp + cShare * cp + lShare * lp) / eleShareRaw
        else
            elePenMax = math.max(0, fp, cp, lp)
        end
        elePenMax = round_n(math.max(0, elePenMax), 1)
    end

    local statSrc = (isMinionDps and type(o.Minion) == "table") and o.Minion or o
    local totalDotDpsVal, avgHitVal
    combinedDps, totalDotDpsVal, avgHitVal = resolve_show_avg_combined_dps(o, statSrc, combinedDps, totalDps, effectiveEnv)
    local speedVal = safe_num(statSrc.Speed, safe_num(o.Speed, 0))
    local hitChanceVal = safe_num(statSrc.HitChance, safe_num(o.HitChance, 0))
    local critChanceVal = safe_num(statSrc.CritChance, safe_num(o.CritChance, 0))
    local critMultVal = safe_num(statSrc.CritMultiplier, safe_num(o.CritMultiplier, 0))
    if fullDps <= 0 then fullDps = combinedDps end

    local manaUnresVal = math.floor(safe_num(o.ManaUnreserved, safe_num(o.Mana, 0)) + 0.5)
    local wardVal = math.floor(safe_num(o.Ward, 0) + 0.5)
    local hasMoM = (safe_num(o.sharedMindOverMatter, 0) > 0)
        or (o.AnySpecificMindOverMatter == true)
        or (o.OnlySharedMindOverMatter == true)
        or (effectiveEnv and effectiveEnv.player and effectiveEnv.player.modDB
            and safe_num(effectiveEnv.player.modDB:Sum("BASE", nil, "DamageTakenFromManaBeforeLife"), 0) > 0)
        or false

    return {
        totalDps = round_n(totalDps, 1),
        combinedDps = round_n(combinedDps, 1),
        fullDps = round_n(fullDps, 1),
        isMinionDps = isMinionDps,
        totalDotDps = round_n(totalDotDpsVal, 1),
        averageHit = round_n(avgHitVal, 1),
        speed = round_n(speedVal, 2),
        reloadTime = round_n(o.EffectiveReloadTime or o.ReloadTime, 3),
        hitChance = round_n(hitChanceVal, 1),
        critChance = round_n(critChanceVal, 2),
        critMultiplier = round_n(critMultVal, 2),

        life = math.floor(safe_num(o.Life, 0) + 0.5),
        energyShield = math.floor(safe_num(o.EnergyShield, 0) + 0.5),
        mana = math.floor(safe_num(o.Mana, 0) + 0.5),
        manaUnreserved = manaUnresVal,
        ward = wardVal,
        hasMoM = hasMoM,
        spirit = math.floor(spiritTotal + 0.5),
        spiritUnreserved = math.floor(spiritUnres + 0.5),

        str = math.floor(safe_num(o.Str, 0) + 0.5),
        dex = math.floor(safe_num(o.Dex, 0) + 0.5),
        intel = math.floor(safe_num(o.Int, 0) + 0.5),
        reqStr = math.floor(safe_num(o.ReqStr, 0) + 0.5),
        reqDex = math.floor(safe_num(o.ReqDex, 0) + 0.5),
        reqInt = math.floor(safe_num(o.ReqInt, 0) + 0.5),

        armour = math.floor(safe_num(o.Armour, 0) + 0.5),
        physDamageReduction = round_n(o.PhysicalDamageReduction, 1),
        evasion = math.floor(safe_num(o.Evasion, 0) + 0.5),
        evadeChance = round_n(o.EvadeChance, 1),
        deflectionRating = math.floor(safe_num(o.DeflectionRating, 0) + 0.5),
        deflectChance = round_n(o.DeflectChance, 1),

        fireRes = math.floor(safe_num(o.FireResist, 0) + 0.5),
        fireResOverCap = math.floor(safe_num(o.FireResistOverCap, 0) + 0.5),
        fireResMax = math.floor(safe_num(o.FireResistMax, 75) + 0.5),
        coldRes = math.floor(safe_num(o.ColdResist, 0) + 0.5),
        coldResOverCap = math.floor(safe_num(o.ColdResistOverCap, 0) + 0.5),
        coldResMax = math.floor(safe_num(o.ColdResistMax, 75) + 0.5),
        lightRes = math.floor(safe_num(o.LightningResist, 0) + 0.5),
        lightResOverCap = math.floor(safe_num(o.LightningResistOverCap, 0) + 0.5),
        lightResMax = math.floor(safe_num(o.LightningResistMax, 75) + 0.5),
        chaosRes = math.floor(safe_num(o.ChaosResist, 0) + 0.5),
        chaosResOverCap = math.floor(safe_num(o.ChaosResistOverCap, 0) + 0.5),
        chaosResMax = math.floor(safe_num(o.ChaosResistMax, 75) + 0.5),

        totalEhp = totalEhp,
        physMaxHit = math.floor(physMax + 0.5),
        fireMaxHit = math.floor(fireMax + 0.5),
        coldMaxHit = math.floor(coldMax + 0.5),
        lightMaxHit = math.floor(lightMax + 0.5),
        chaosMaxHit = math.floor(chaosMax + 0.5),
        worstMaxHit = math.floor(worstVal + 0.5),
        worstMaxHitType = worstKind,

        lifeLeechRate = round_n(o.LifeLeechGainRate, 1),
        manaLeechRate = round_n(o.ManaLeechGainRate, 1),
        lifeRegen = round_n(o.LifeRegenRecovery, 1),
        manaRegen = round_n(o.ManaRegenRecovery or o.ManaRegen, 1),
        moveSpeedPct = moveSpeedPct,

        manaCost = manaSustain.manaCost,
        manaCostPerSec = manaSustain.manaCostPerSec,
        bossManaRecovery = manaSustain.bossManaRecovery,
        manaSustainNet = manaSustain.manaSustainNet,

        spiritReservedStrict = spiritStrict.spiritReservedStrict,
        spiritUnreservedStrict = spiritStrict.spiritUnreservedStrict,
        spiritHeadroomWarning = spiritStrict.spiritHeadroomWarning,

        blockChance = blockChance,
        esRechargeRate = esRechargeRate,
        elePenMax = elePenMax,
        eleDpsShare = eleDpsShare,
    }
end

local function effective_primary_dps(metrics, useFull)
    if not metrics then return 0 end
    if useFull then
        local f = safe_num(metrics.fullDps, 0)
        if f > 0 then return f end
    end
    local c = safe_num(metrics.combinedDps, 0)
    if c > 0 then return c end
    local dot = safe_num(metrics.totalDotDps, 0)
    if dot > 0 then return dot end
    local avg = safe_num(metrics.averageHit, 0)
    if avg > 0 then return avg end
    return safe_num(metrics.totalDps, 0)
end

local function has_multi_full_dps(b)
    local cnt = 0
    local hasMultiCount = false
    for _, sg in ipairs((b and b.skillsTab and b.skillsTab.socketGroupList) or {}) do
        if sg.enabled ~= false and sg.includeInFullDPS then
            cnt = cnt + 1
            if (opt_num(sg.groupCount) or 1) > 1 then
                hasMultiCount = true
            end
            for _, g in ipairs(sg.gemList or {}) do
                if g and g.enabled ~= false then
                    if (opt_num(g.count) or 1) > 1 then
                        hasMultiCount = true
                        break
                    end
                    local tags = g.gemData and g.gemData.tags
                    local ge = (g.gemData and g.gemData.grantedEffect)
                        or (g.skillId and b.data and b.data.skills and b.data.skills[g.skillId])
                    local isMinionOrTotem = (tags and (tags.minion == true or tags.totem == true))
                        or (ge and ge.skillTypes and SkillType and (
                            ge.skillTypes[SkillType.Minion] == true
                            or ge.skillTypes[SkillType.SummonsTotem] == true
                            or ge.skillTypes[SkillType.Totemable] == true
                        ))
                    if isMinionOrTotem then
                        hasMultiCount = true
                        break
                    end
                end
            end
        end
    end
    return cnt > 1 or hasMultiCount
end

local function inject_config_companion_flags(modList, inp)
    if not modList or not inp then return end
    local rage = opt_num(inp["multiplierRage"])
    if rage and rage > 0 then
        modList:NewMod("Condition:CanGainRage", "FLAG", true, "Config")
    end
    if inp["conditionEnemyFireExposure"] == true then
        modList:NewMod("Condition:CanApplyFireExposure", "FLAG", true, "Config")
    end
    if inp["conditionEnemyColdExposure"] == true then
        modList:NewMod("Condition:CanApplyColdExposure", "FLAG", true, "Config")
    end
    if inp["conditionEnemyLightningExposure"] == true then
        modList:NewMod("Condition:CanApplyLightningExposure", "FLAG", true, "Config")
    end
end

local function detect_boss_skill_profile(b, bossIdx)
    if not bossIdx or not b or not b.skillsTab or not b.skillsTab.socketGroupList then
        return nil
    end
    local sg = b.skillsTab.socketGroupList[bossIdx]
    if not sg or sg.enabled == false then
        return nil
    end
    local isShockburst = false
    local shockburstGem = nil
    local hasCloseCombat = false
    for _, g in ipairs(sg.gemList or {}) do
        if g and g.enabled ~= false then
            local gNameLo = (g.nameSpec or ""):lower()
            local gSkillId = g.skillId or ""
            local gd = g.gemData
            if gSkillId == "ShockburstShardsPlayer"
                or (gd and (gd.additionalGrantedEffectId1 == "ShockburstShardsPlayer"
                    or gd.grantedEffectId == "ShockburstShardsPlayer"
                    or gd.name == "Shockburst Shards"))
                or gNameLo == "shockburst shards"
            then
                isShockburst = true
                shockburstGem = g
            end
            if gSkillId:find("CloseCombat", 1, true)
                or (gd and gd.grantedEffectId and gd.grantedEffectId:find("CloseCombat", 1, true))
                or gNameLo:find("close combat", 1, true)
            then
                hasCloseCombat = true
            end
        end
    end
    return {
        bossIdx = bossIdx,
        isShockburst = isShockburst,
        shockburstGem = shockburstGem,
        hasCloseCombat = hasCloseCombat,
        isPointBlank = isShockburst or hasCloseCombat,
    }
end

local function build_boss_eval_context(b, profile)
    if not profile or not profile.isPointBlank then
        return nil
    end
    local activeSet = b.configTab and b.configTab.configSets and b.configTab.configSets[b.configTab.activeConfigSetId]
    local inp = (activeSet and activeSet.input) or (b.configTab and b.configTab.input)
    if not inp then return nil end

    local origDist = inp["enemyDistance"]
    local origShock = inp["conditionEnemyShocked"]
    local origModList = b.configTab.modList
    local origEnemyModList = b.configTab.enemyModList

    -- v6.0 Deliverable 4: Point-blank 1.2m (12 decimetres) for Shockburst Shards / Close Combat Boss eval!
    local bossDist = (type(origDist) == "number" and origDist > 0 and origDist < 12) and origDist or 12
    local bossShock = origShock
    if profile.isShockburst then
        -- Shockburst Shards Pulse requires Shock / Electrocute on the target!
        bossShock = true
    end

    local okBuild, bossModList, bossEnemyModList = pcall(function()
        inp["enemyDistance"] = bossDist
        inp["conditionEnemyShocked"] = bossShock
        if b.configTab.input and b.configTab.input ~= inp then
            b.configTab.input["enemyDistance"] = bossDist
            b.configTab.input["conditionEnemyShocked"] = bossShock
        end
        b.configTab:BuildModList()
        inject_config_companion_flags(b.configTab.modList, inp)
        return b.configTab.modList, b.configTab.enemyModList
    end)

    inp["enemyDistance"] = origDist
    inp["conditionEnemyShocked"] = origShock
    if b.configTab.input and b.configTab.input ~= inp then
        b.configTab.input["enemyDistance"] = origDist
        b.configTab.input["conditionEnemyShocked"] = origShock
    end
    b.configTab.modList = origModList
    b.configTab.enemyModList = origEnemyModList

    if not okBuild then
        return nil
    end
    return {
        enemyDistance = bossDist,
        conditionEnemyShocked = bossShock,
        modList = bossModList,
        enemyModList = bossEnemyModList,
    }
end

-- v6.0 Deliverables 3 & 4: Evaluate Boss skill at point-blank 1.2m (when Shockburst/Close Combat),
-- and merge BOTH statSet 1 (Fragments * projCount) + statSet 2 (Pulse) for ShockburstShardsPlayer!
local function eval_boss_skill(b, extraOverride)
    local cFunc = ARC_BRIDGE.state.calcFunc
    local profile = ARC_BRIDGE.state.bossProfile
    if not cFunc or not profile or not profile.bossIdx then
        return nil
    end

    local ov = {}
    if type(extraOverride) == "table" then
        for k, v in pairs(extraOverride) do
            ov[k] = v
        end
    end
    ov.mainSocketGroup = profile.bossIdx

    local ctx = ARC_BRIDGE.state.bossEvalContext
    local activeSet = b.configTab and b.configTab.configSets and b.configTab.configSets[b.configTab.activeConfigSetId]
    local inp = (activeSet and activeSet.input) or (b.configTab and b.configTab.input)
    local origDist, origShock, origModList, origEnemyModList
    if ctx and inp then
        origDist = inp["enemyDistance"]
        origShock = inp["conditionEnemyShocked"]
        origModList = b.configTab.modList
        origEnemyModList = b.configTab.enemyModList
        inp["enemyDistance"] = ctx.enemyDistance
        inp["conditionEnemyShocked"] = ctx.conditionEnemyShocked
        if b.configTab.input and b.configTab.input ~= inp then
            b.configTab.input["enemyDistance"] = ctx.enemyDistance
            b.configTab.input["conditionEnemyShocked"] = ctx.conditionEnemyShocked
        end
        b.configTab.modList = ctx.modList
        b.configTab.enemyModList = ctx.enemyModList
    end

    local ok, result = pcall(function()
        if profile.isShockburst and profile.shockburstGem then
            local gem = profile.shockburstGem
            local origStatSet = gem.statSet
            local okS, resS = pcall(function()
                gem.statSet = { ["ShockburstShardsPlayer"] = 1 }
                local out1 = cFunc(ov, false, nil, true)
                gem.statSet = { ["ShockburstShardsPlayer"] = 2 }
                local out2 = cFunc(ov, false, nil, true)

                local fragDps = out1 and safe_num(out1.CombinedDPS, safe_num(out1.TotalDPS, 0)) or 0
                if fragDps <= 0 and out1 then fragDps = safe_num(out1.TotalDPS, 0) end
                local pulseDps = out2 and safe_num(out2.CombinedDPS, safe_num(out2.TotalDPS, 0)) or 0
                if pulseDps <= 0 and out2 then pulseDps = safe_num(out2.TotalDPS, 0) end

                local qualBonus = math.floor(safe_num(gem.quality, 0) * 0.1)
                local rawProj = out1 and opt_num(out1.ProjectileCount) or nil
                local projCount = (rawProj and rawProj > 1)
                    and math.floor(rawProj + 0.5)
                    or (8 + qualBonus)
                projCount = math.max(1, projCount)

                local mergedDps = (projCount * fragDps) + pulseDps
                return {
                    dps = round_n(mergedDps, 1),
                    singleFragDps = round_n(fragDps, 1),
                    pulseDps = round_n(pulseDps, 1),
                    projCount = projCount,
                    mergedDps = round_n(mergedDps, 1),
                    out = out1,
                }
            end)
            gem.statSet = origStatSet
            if not okS then error(resS) end
            return resS
        else
            local bOut = cFunc(ov, false, nil, true)
            if not bOut then return nil end
            local tDps = safe_num(bOut.TotalDPS, 0)
            local cDps = safe_num(bOut.CombinedDPS, tDps)
            if cDps <= 0 then cDps = tDps end
            local bStatSrc = bOut
            -- Check Minion CombinedDPS / TotalDPS when the boss skill is a minion skill!
            if type(bOut.Minion) == "table" then
                local mTotal = safe_num(bOut.Minion.TotalDPS, 0)
                local mComb = safe_num(bOut.Minion.CombinedDPS, mTotal)
                if mComb <= 0 and mTotal > 0 then mComb = mTotal end
                if mComb > 0 and (cDps <= 0 or mComb > cDps) then
                    cDps = mComb
                    tDps = (mTotal > 0) and mTotal or mComb
                    bStatSrc = bOut.Minion
                end
            end
            -- Mirror extract_output_metrics showAverage + TotalDotDPS recovery for Hammer of the Gods,
            -- Snipe, Flameblast, Plasma Blast Bleed/Ignite boss DPS!
            cDps = resolve_show_avg_combined_dps(bOut, bStatSrc, cDps, tDps, nil)
            if cDps <= 0 then
                local dot = safe_num(bOut.TotalDotDPS, 0)
                local mDot = (type(bOut.Minion) == "table") and safe_num(bOut.Minion.TotalDotDPS, 0) or 0
                if math.max(dot, mDot) > 0 then
                    cDps = math.max(dot, mDot)
                else
                    cDps = safe_num(bStatSrc.AverageDamage, safe_num(bOut.AverageDamage, 0))
                end
            end
            return {
                dps = round_n(cDps, 1),
                out = bOut,
            }
        end
    end)

    if ctx and inp then
        inp["enemyDistance"] = origDist
        inp["conditionEnemyShocked"] = origShock
        if b.configTab.input and b.configTab.input ~= inp then
            b.configTab.input["enemyDistance"] = origDist
            b.configTab.input["conditionEnemyShocked"] = origShock
        end
        b.configTab.modList = origModList
        b.configTab.enemyModList = origEnemyModList
    end

    if ok then
        return result
    end
    return nil
end

local function refresh_warm_calculators()
    local b = __mainObject__.main.modes["BUILD"]
    build = b
    local clearIdx = ARC_BRIDGE.state.clearSkillIndex or b.mainSocketGroup or 1
    if clearIdx < 1 or clearIdx > #b.skillsTab.socketGroupList then
        clearIdx = 1
    end
    b.mainSocketGroup = clearIdx
    b.buildFlag = true
    runCallback("OnFrame")

    -- Single OnFrame pass: PoB2's calcFunc accepts `override.mainSocketGroup` directly!
    local cFunc, cBase = b.calcsTab:GetMiscCalculator()
    ARC_BRIDGE.state.calcFunc = cFunc
    ARC_BRIDGE.state.calcBase = cBase
    ARC_BRIDGE.state.mainEnv = b.calcsTab and b.calcsTab.mainEnv or nil

    local bossIdx = ARC_BRIDGE.state.bossSkillIndex
    if bossIdx and bossIdx ~= clearIdx and bossIdx >= 1 and bossIdx <= #b.skillsTab.socketGroupList then
        local profile = detect_boss_skill_profile(b, bossIdx)
        ARC_BRIDGE.state.bossProfile = profile
        ARC_BRIDGE.state.bossEvalContext = build_boss_eval_context(b, profile)
        local bossEval = eval_boss_skill(b, nil)
        ARC_BRIDGE.state.bossBaseEval = bossEval
        ARC_BRIDGE.state.bossCalcBase = bossEval and bossEval.out or nil
    else
        ARC_BRIDGE.state.bossProfile = nil
        ARC_BRIDGE.state.bossEvalContext = nil
        ARC_BRIDGE.state.bossBaseEval = nil
        ARC_BRIDGE.state.bossCalcBase = nil
    end
end

local function get_active_skill_name(b, idx)
    local sg = b.skillsTab.socketGroupList[idx or b.mainSocketGroup or 1]
    if not sg then return "Default Attack" end
    if sg.label and sg.label ~= "" then return sg.label end
    if sg.gemList and sg.gemList[1] and sg.gemList[1].nameSpec and sg.gemList[1].nameSpec ~= "" then
        return sg.gemList[1].nameSpec
    end
    return "Skill #" .. tostring(idx or 1)
end

local function truncate_utf8_bytes(s, maxBytes)
    if type(s) ~= "string" or #s <= maxBytes then return s end
    local cut = maxBytes
    while cut > 0 do
        local b = s:byte(cut)
        if b < 0x80 then
            break
        elseif b >= 0xC0 then
            local need = (b >= 0xF0) and 4 or ((b >= 0xE0) and 3 or 2)
            if cut + need - 1 <= maxBytes then
                return s:sub(1, cut + need - 1)
            else
                return s:sub(1, cut - 1)
            end
        end
        cut = cut - 1
    end
    return s:sub(1, cut)
end

local function is_safe_config_key(k)
    if type(k) ~= "string" or k == "" or #k > 96 then return false end
    local lo = k:lower()
    if lo == "custommods" or lo == "placeholder" then return false end
    if lo:match("^show") or lo:match("^tab") or lo:match("^search") or lo:match("^sort") then
        return false
    end
    return true
end

local function sanitize_config_scalar(v)
    local tv = type(v)
    if tv == "boolean" then
        return v
    elseif tv == "number" then
        if v == v and v ~= math.huge and v ~= -math.huge then
            return v
        end
    elseif tv == "string" then
        if v ~= "" and #v <= 128 then
            return v
        end
    end
    return nil
end

local function extract_xml_config_keys(rootNode)
    local keys = {}
    if type(rootNode) ~= "table" then return keys end
    for _, child in ipairs(rootNode) do
        if type(child) == "table" and child.elem == "Config" then
            local activeId = tostring((child.attrib and child.attrib.activeConfigSet) or "1")
            local matchedSet = nil
            local firstSet = nil
            local directInputs = {}
            for _, node in ipairs(child) do
                if type(node) == "table" then
                    if node.elem == "ConfigSet" then
                        if not firstSet then firstSet = node end
                        if tostring((node.attrib and node.attrib.id) or "") == activeId then
                            matchedSet = node
                        end
                    elseif node.elem == "Input" and node.attrib and type(node.attrib.name) == "string" then
                        directInputs[#directInputs + 1] = node.attrib.name
                    end
                end
            end
            local chosen = matchedSet or firstSet
            if chosen then
                for _, sub in ipairs(chosen) do
                    if type(sub) == "table" and sub.elem == "Input" and sub.attrib and type(sub.attrib.name) == "string" then
                        keys[sub.attrib.name] = true
                    end
                end
            else
                for _, nm in ipairs(directInputs) do
                    keys[nm] = true
                end
            end
            break
        end
    end
    return keys
end

local function extract_imported_config_inputs(b, explicitXmlKeys)
    local out = {}
    if not b or not b.configTab then return out end
    local activeCfgSet = b.configTab.configSets and b.configTab.configSets[b.configTab.activeConfigSetId]
    local inp = (activeCfgSet and activeCfgSet.input) or b.configTab.input
    if type(inp) ~= "table" then return out end
    local defaults = type(b.configTab.defaultState) == "table" and b.configTab.defaultState or {}

    local primaryKeys = {}
    local secondaryKeys = {}
    for k, v in pairs(inp) do
        if is_safe_config_key(k) then
            local sv = sanitize_config_scalar(v)
            if sv ~= nil then
                local isExplicit = (type(explicitXmlKeys) == "table" and explicitXmlKeys[k] == true)
                local def = defaults[k]
                local isNonDefault = false
                if def ~= nil then
                    isNonDefault = (sv ~= def)
                else
                    if type(sv) == "boolean" then
                        isNonDefault = (sv == true)
                    elseif type(sv) == "number" then
                        isNonDefault = (sv ~= 0)
                    elseif type(sv) == "string" then
                        isNonDefault = (sv ~= "")
                    end
                end
                if isExplicit then
                    primaryKeys[#primaryKeys + 1] = k
                elseif isNonDefault then
                    secondaryKeys[#secondaryKeys + 1] = k
                end
            end
        end
    end
    table.sort(primaryKeys)
    table.sort(secondaryKeys)

    local count = 0
    for _, k in ipairs(primaryKeys) do
        if count >= 120 then break end
        out[k] = sanitize_config_scalar(inp[k])
        count = count + 1
    end
    for _, k in ipairs(secondaryKeys) do
        if count >= 120 then break end
        if out[k] == nil then
            out[k] = sanitize_config_scalar(inp[k])
            count = count + 1
        end
    end
    return out
end

local function serialize_gem_obj(g)
    local cnt = opt_num(g.count)
    local entry = {
        name = g.nameSpec or "",
        level = safe_u32(opt_num(g.level) or 1),
        quality = safe_u32(opt_num(g.quality) or 0),
        enabled = g.enabled ~= false,
        count = (cnt and cnt >= 1) and safe_u32(cnt) or 1,
    }
    local sm = opt_str(g.skillMinion) or opt_str(g.skillMinionCalcs)
    if sm then
        entry.skillMinion = sm
    end
    local sms = opt_num(g.skillMinionSkill) or opt_num(g.skillMinionSkillCalcs)
    if sms and sms >= 1 then
        entry.skillMinionSkill = math.floor(sms)
    end
    return entry
end

local function apply_combat_config(b, cfg)
    cfg = type(cfg) == "table" and cfg or {}
    local activeCfgSet = b.configTab.configSets and b.configTab.configSets[b.configTab.activeConfigSetId]
    local inp = (activeCfgSet and activeCfgSet.input) or b.configTab.input
    local defaults = type(b.configTab.defaultState) == "table" and b.configTab.defaultState or {}

    -- Reset any previously-applied imported PoB2 config keys back to PoB2 defaults before re-applying
    if type(ARC_BRIDGE.state.importedConfigInputs) == "table" then
        for k in pairs(ARC_BRIDGE.state.importedConfigInputs) do
            if is_safe_config_key(k) then
                local def = defaults[k]
                if def == false or def == 0 or def == "" then
                    inp[k] = nil
                else
                    inp[k] = def
                end
            end
        end
    end

    -- FIRST: apply preserved PoB2 XML combat config inputs (safe scalar bool/num/string, capped at 120 keys)
    local appliedImported = nil
    if type(cfg.importedConfigInputs) == "table" then
        local keys = {}
        for k in pairs(cfg.importedConfigInputs) do
            if is_safe_config_key(k) then
                keys[#keys + 1] = k
            end
        end
        table.sort(keys)
        local applied = {}
        local count = 0
        for _, k in ipairs(keys) do
            if count >= 120 then break end
            local sv = sanitize_config_scalar(cfg.importedConfigInputs[k])
            if sv ~= nil then
                inp[k] = sv
                applied[k] = sv
                count = count + 1
            end
        end
        if count > 0 then
            appliedImported = applied
        end
    end
    ARC_BRIDGE.state.importedConfigInputs = appliedImported

    -- THEN: apply explicit Omen PobCombatConfig overrides ON TOP so user toggles always win!
    local isFullConfig = (cfg.enemyShocked ~= nil or cfg.autoResistancePenalty ~= nil or cfg.fullMana ~= nil)
    ARC_BRIDGE.state.autoResistancePenalty = (cfg.autoResistancePenalty ~= false)
    local rp = opt_num(cfg.resistancePenalty)
    if rp ~= nil then
        inp["resistancePenalty"] = rp
    end
    local boss = opt_str(cfg.enemyIsBoss)
    if boss then
        inp["enemyIsBoss"] = boss
    elseif not opt_str(inp["enemyIsBoss"]) then
        inp["enemyIsBoss"] = (b.characterLevel >= 80) and "Boss" or "None"
    end
    local elvl = opt_num(cfg.enemyLevel)
    if elvl and elvl > 0 then
        inp["enemyLevel"] = elvl
    elseif isFullConfig then
        inp["enemyLevel"] = nil
    end
    local edist = opt_num(cfg.enemyDistance)
    if edist ~= nil then
        inp["enemyDistance"] = edist
    end

    if cfg.fullMana ~= nil then inp["conditionFullMana"] = cfg.fullMana == true or nil end
    if cfg.onslaught ~= nil then inp["buffOnslaught"] = cfg.onslaught == true or nil end
    if cfg.leeching ~= nil then inp["conditionLeeching"] = cfg.leeching == true or nil end
    if cfg.enemyShocked ~= nil then inp["conditionEnemyShocked"] = cfg.enemyShocked == true or nil end
    if cfg.enemyBlinded ~= nil then inp["conditionEnemyBlinded"] = cfg.enemyBlinded == true or nil end
    if cfg.moving ~= nil then inp["conditionMoving"] = cfg.moving == true or nil end

    -- Extended PoE 2 combat mechanics (verified ConfigOptions.lua var names!)
    if cfg.useFrenzyCharges ~= nil then
        inp["useFrenzyCharges"] = cfg.useFrenzyCharges == true or nil
        local fc = opt_num(cfg.frenzyCharges)
        inp["overrideFrenzyCharges"] = (cfg.useFrenzyCharges == true and fc and fc > 0) and math.floor(fc) or nil
    elseif opt_num(cfg.frenzyCharges) and opt_num(cfg.frenzyCharges) > 0 then
        inp["overrideFrenzyCharges"] = math.floor(opt_num(cfg.frenzyCharges))
    end

    if cfg.usePowerCharges ~= nil then
        inp["usePowerCharges"] = cfg.usePowerCharges == true or nil
        local pc = opt_num(cfg.powerCharges)
        inp["overridePowerCharges"] = (cfg.usePowerCharges == true and pc and pc > 0) and math.floor(pc) or nil
    elseif opt_num(cfg.powerCharges) and opt_num(cfg.powerCharges) > 0 then
        inp["overridePowerCharges"] = math.floor(opt_num(cfg.powerCharges))
    end

    if cfg.useEnduranceCharges ~= nil then
        inp["useEnduranceCharges"] = cfg.useEnduranceCharges == true or nil
        local ec = opt_num(cfg.enduranceCharges)
        inp["overrideEnduranceCharges"] = (cfg.useEnduranceCharges == true and ec and ec > 0) and math.floor(ec) or nil
    elseif opt_num(cfg.enduranceCharges) and opt_num(cfg.enduranceCharges) > 0 then
        inp["overrideEnduranceCharges"] = math.floor(opt_num(cfg.enduranceCharges))
    end

    local rage = opt_num(cfg.rage)
    if rage and rage > 0 then
        inp["multiplierRage"] = math.floor(rage)
    elseif isFullConfig then
        inp["multiplierRage"] = nil
    end

    local shockEff = opt_num(cfg.shockEffect)
    if cfg.enemyShocked ~= nil then
        inp["conditionShockEffect"] = (cfg.enemyShocked == true and shockEff and shockEff > 0) and math.floor(shockEff) or nil
    elseif shockEff and shockEff > 0 then
        inp["conditionShockEffect"] = math.floor(shockEff)
    end

    if cfg.enemyFireExposure ~= nil then inp["conditionEnemyFireExposure"] = cfg.enemyFireExposure == true or nil end
    if cfg.enemyColdExposure ~= nil then inp["conditionEnemyColdExposure"] = cfg.enemyColdExposure == true or nil end
    if cfg.enemyLightningExposure ~= nil then inp["conditionEnemyLightningExposure"] = cfg.enemyLightningExposure == true or nil end
    if cfg.enemyArmourBroken ~= nil then inp["conditionEnemyArmourBroken"] = cfg.enemyArmourBroken == true or nil end
    -- Clear stale partial armour break count from any imported PoB2 XML when full armour break is active or no explicit partial break is imported (C3)
    if inp["conditionEnemyArmourBroken"] == true or not (appliedImported and opt_num(appliedImported["multiplierArmourBreak"])) then
        inp["multiplierArmourBreak"] = nil
    end

    local tw = opt_num(cfg.tailwindStacks)
    if tw and tw > 0 then
        inp["multiplierTailwind"] = math.floor(tw)
    elseif isFullConfig then
        inp["multiplierTailwind"] = nil
    end
    if cfg.arcaneSurge ~= nil then inp["buffArcaneSurge"] = cfg.arcaneSurge == true or nil end

    -- Clear legacy input.customMods so ConfigTab:BuildModList never falls back to stale imported mods
    inp["customMods"] = nil

    local customLines = {}
    local seenFromCfg = {}
    local function append_custom_text(txt, skipIfSeen)
        if type(txt) ~= "string" then return end
        for line in txt:gmatch("[^\r\n]+") do
            local trimmed = line:match("^%s*(.-)%s*$")
            if trimmed and trimmed ~= "" then
                if not (skipIfSeen and seenFromCfg[trimmed]) then
                    customLines[#customLines + 1] = trimmed
                    if not skipIfSeen then
                        seenFromCfg[trimmed] = true
                    end
                end
            end
        end
    end
    if type(cfg.customMods) == "table" then
        for _, line in ipairs(cfg.customMods) do
            append_custom_text(line, false)
        end
    elseif type(cfg.customMods) == "string" then
        append_custom_text(cfg.customMods, false)
    end
    if type(cfg.importedCustomMods) == "string" then
        append_custom_text(cfg.importedCustomMods, true)
    end

    local mergedCustomText = table.concat(customLines, "\n")
    if activeCfgSet then
        activeCfgSet.customModsList = {
            {
                title = "Omen Quests & Custom",
                enabled = true,
                text = mergedCustomText,
            }
        }
    elseif mergedCustomText ~= "" then
        inp["customMods"] = mergedCustomText
    end
    if b.configTab.input ~= inp then
        b.configTab.input = inp
    end
    if b.configTab.UpdateControls then
        pcall(function() b.configTab:UpdateControls() end)
    end
    b.configTab:BuildModList()

    -- C3 fix: inject companion enable flags on player's modList when user explicitly toggles Rage / Elemental Exposure
    -- (ConfigOptions.lua gates multiplierRage on Condition:CanGainRage and Exposures on
    -- enemyModList's ActorCondition{actor="enemy", var="CanApply*Exposure"} -> enemy.enemy = player.modDB!)
    inject_config_companion_flags(b.configTab.modList, inp)
end

local function extract_custom_mods(b)
    local out = {}
    local seenInBlocks = {}
    local function push_text(txt, skipIfSeen)
        if type(txt) ~= "string" or txt == "" then return end
        for line in txt:gmatch("[^\r\n]+") do
            local trimmed = line:match("^%s*(.-)%s*$")
            if trimmed and trimmed ~= "" then
                if not (skipIfSeen and seenInBlocks[trimmed]) then
                    out[#out + 1] = trimmed
                    if not skipIfSeen then
                        seenInBlocks[trimmed] = true
                    end
                end
            end
        end
    end
    local activeCfgSet = b.configTab and b.configTab.configSets and b.configTab.configSets[b.configTab.activeConfigSetId]
    if activeCfgSet and activeCfgSet.customModsList then
        for _, blk in ipairs(activeCfgSet.customModsList) do
            if blk.enabled ~= false and type(blk.text) == "string" and blk.text ~= "" then
                push_text(blk.text, false)
            end
        end
    end
    local legacyTxt = opt_str(b.configTab and b.configTab.input and b.configTab.input.customMods)
    if legacyTxt then
        push_text(legacyTxt, true)
    end
    return out
end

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

    local usedPassives, ascPassives, _, _, ws1Used, ws2Used = b.spec:CountAllocNodes()
    -- C2 fix: subtract shared weapon set points (matches Build.lua:1022, 1051!)
    local normalPassives = math.max(0, (usedPassives or 0) - math.min(ws1Used or 0, ws2Used or 0))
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
            equippedSlots[sName] = {
                name = item.name or item.title or item.baseName or "",
                baseName = item.baseName or "",
                rarity = item.rarity or "NORMAL",
                itemLevel = safe_u32(item.itemLevel),
                type = item.type or "",
                subType = (item.base and item.base.subType) or "",
                sockets = safe_u32(item.itemSocketCount),
                runes = extract_runes_list(item),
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

    local inp = b.configTab.input or {}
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
            resistancePenalty = math.floor(safe_num(inp["resistancePenalty"], 0) + 0.5),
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
            if wsNum and (wsNum == 1 or wsNum == 2) then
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

    -- 4. Apply combat config & campaign quest bonuses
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

local function is_non_sim_meta_line(line)
    if type(line) ~= "string" then return true end
    local s = line:match("^%s*(.-)%s*$") or ""
    if s == "" then return true end
    if s:match("^Grants Skill:") then return true end
    if s == "Desecrated Prefix" or s == "Desecrated Suffix" then return true end
    if s == "Corrupted" or s == "Twice Corrupted" or s == "Sanctified" or s == "Mirrored" or s == "Unidentified" then return true end
    if s:match("^%(.+%)$") then return true end
    if s:match('^".+"$') then return true end
    if s:match("^Requires ") or s:match("^Item Level:") or s:match("^Limited to:") then return true end
    if s:match("^Has %d+ Charm Slot") or s:match("^Charm Slots:") then return true end
    return false
end

local function extract_parsed_item_info(item)
    local modLines = {}
    local unparsedCnt = 0
    local function addLines(list, category)
        if type(list) ~= "table" then return end
        for _, m in ipairs(list) do
            if type(m) == "table" and m.line and m.line ~= "" then
                -- CRITICAL-2 fix: resolve Ctrl+Alt+C unrolled range lines via PoB2's itemLib.applyRange
                -- (matching Item.lua:2970-2973 so implicits, unique mods, and hybrid 2nd lines keep exact rolls!)
                local resolvedLine = m.line
                if m.range and itemLib and itemLib.applyRange and resolvedLine:find("%((%-?%d+%.?%d*)%-(%-?%d+%.?%d*)%)") then
                    resolvedLine = itemLib.applyRange(resolvedLine:gsub("\n", " "), m.range, m.valueScalar, m.corruptedRange)
                end
                local strictParsed = (m.extra == nil) and (m.modList ~= nil and #m.modList > 0)
                local isMeta = is_non_sim_meta_line(resolvedLine)
                if not strictParsed and not isMeta and m.disabled ~= true then
                    unparsedCnt = unparsedCnt + 1
                end
                local displayParsed = strictParsed or (resolvedLine:match("^%s*Grants Skill:") ~= nil)
                modLines[#modLines + 1] = {
                    line = resolvedLine,
                    category = category,
                    fractured = m.fractured == true,
                    crafted = m.crafted == true,
                    desecrated = m.desecrated == true,
                    mutated = m.mutated == true,
                    parsed = displayParsed,
                }
            end
        end
    end
    addLines(item.enchantModLines, "enchant")
    addLines(item.runeModLines, "rune")
    addLines(item.buffModLines, "buff")
    addLines(item.implicitModLines, "implicit")
    addLines(item.explicitModLines, "explicit")

    local wData = item.weaponData and item.weaponData[1]
    local weaponInfo = nil
    if wData then
        weaponInfo = {
            totalDps = round_n(wData.TotalDPS, 1),
            physDps = round_n(wData.PhysicalDPS, 1),
            eleDps = round_n(wData.ElementalDPS, 1),
            chaosDps = round_n(wData.ChaosDPS, 1),
            attackRate = round_n(wData.AttackRate, 2),
            critChance = round_n(wData.CritChance, 2),
        }
    end
    local armourInfo = nil
    if item.armourData then
        armourInfo = {
            armour = math.floor(safe_num(item.armourData.Armour, 0) + 0.5),
            evasion = math.floor(safe_num(item.armourData.Evasion, 0) + 0.5),
            energyShield = math.floor(safe_num(item.armourData.EnergyShield, 0) + 0.5),
            blockChance = round_n(item.armourData.BlockChance, 1),
            ward = safe_i64(item.armourData.Ward or 0),
        }
    end

    local runesList = {}
    if type(item.runes) == "table" then
        for _, rn in ipairs(item.runes) do
            if type(rn) == "string" and rn ~= "" and rn ~= "None" then
                runesList[#runesList + 1] = rn
            end
        end
    end

    return {
        name = item.name or item.title or "",
        title = item.title or item.name or "",
        baseName = item.baseName or "",
        rarity = item.rarity or "NORMAL",
        itemType = item.type or "",
        subType = item.base and item.base.subType or "",
        itemLevel = safe_u32(item.itemLevel),
        quality = safe_u32(item.quality),
        corrupted = item.corrupted == true,
        sanctified = item.sanctified == true,
        doubleCorrupted = item.doubleCorrupted == true,
        mirrored = item.mirrored == true,
        mutated = (item.mutated == true),
        spiritValue = safe_i64(item.spiritValue or 0),
        charmLimit = safe_u32(item.charmLimit or 0),
        unparsedModCount = safe_u32(unparsedCnt),
        sockets = safe_u32(item.itemSocketCount),
        runes = runesList,
        requirements = {
            level = safe_u32(item.requirements and item.requirements.level),
            str = safe_u32(item.requirements and (item.requirements.strMod or item.requirements.str)),
            dex = safe_u32(item.requirements and (item.requirements.dexMod or item.requirements.dex)),
            intel = safe_u32(item.requirements and (item.requirements.intMod or item.requirements.int)),
        },
        weapon = weaponInfo,
        armour = armourInfo,
        modLines = modLines,
    }
end

local function compute_pct_delta(baseVal, newVal)
    baseVal = safe_num(baseVal, 0)
    newVal = safe_num(newVal, 0)
    if baseVal <= 0.001 then
        if newVal <= 0.001 then return 0 end
        return 100.0
    end
    local pct = ((newVal - baseVal) / baseVal) * 100.0
    if pct > 1000.0 then pct = 1000.0 end
    if pct < -100.0 then pct = -100.0 end
    return round_n(pct, 2)
end

local function is_unique_or_special_item(item)
    if not item then return false end
    if item.rarity == "UNIQUE" or item.rarity == "RELIC" then return true end
    if item.mutated == true or item.desecrated == true then return true end
    for _, list in ipairs({ item.enchantModLines, item.implicitModLines, item.explicitModLines, item.runeModLines }) do
        if type(list) == "table" then
            for _, m in ipairs(list) do
                if type(m) == "table" and (m.mutated == true or m.desecrated == true) then
                    return true
                end
            end
        end
    end
    return false
end

local function detect_build_spirit_minion_totem_flags(b, baseOut, baseMetrics)
    local hasSpiritOrMinion = false
    local hasTotem = false
    if baseMetrics then
        if (baseMetrics.spiritReservedStrict or 0) > 0
            or ((baseMetrics.spirit or 0) - (baseMetrics.spiritUnreserved or 0)) > 0
            or baseMetrics.isMinionDps == true
        then
            hasSpiritOrMinion = true
        end
    end
    if baseOut and safe_num(baseOut.ActiveTotemLimit, 0) > 0 then
        hasTotem = true
    end
    for _, sg in ipairs((b and b.skillsTab and b.skillsTab.socketGroupList) or {}) do
        if sg and sg.enabled ~= false then
            for _, g in ipairs(sg.gemList or {}) do
                if g and g.enabled ~= false then
                    local tags = g.gemData and g.gemData.tags
                    local ge = (g.gemData and g.gemData.grantedEffect)
                        or (g.skillId and b.data and b.data.skills and b.data.skills[g.skillId])
                    local st = ge and ge.skillTypes
                    if (tags and tags.minion == true)
                        or (st and SkillType and (
                            st[SkillType.Minion] == true
                            or st[SkillType.CreatesMinion] == true
                            or st[SkillType.HasReservation] == true
                            or st[SkillType.Aura] == true
                            or st[SkillType.Herald] == true
                            or st[SkillType.Persistent] == true
                        ))
                    then
                        hasSpiritOrMinion = true
                    end
                    if (tags and tags.totem == true)
                        or (st and SkillType and (
                            st[SkillType.SummonsTotem] == true
                            or st[SkillType.Totemable] == true
                            or st[SkillType.TotemsAreBallistae] == true
                        ))
                    then
                        hasTotem = true
                    end
                end
            end
        end
    end
    return hasSpiritOrMinion, hasTotem
end

local function item_bonus_totem_limit(it)
    if not it then return 0 end
    local total = 0
    if it.baseModList and type(it.baseModList.Sum) == "function" then
        total = safe_num(it.baseModList:Sum("BASE", nil, "ActiveTotemLimit", "ActiveBallistaLimit"), 0)
    end
    if total == 0 and type(it.raw) == "string" then
        local lo = it.raw:lower()
        for n in lo:gmatch("([%+%-]?%d+)%s+to%s+maximum%s+number%s+of%s+summoned%s+[%a%s]*totems?") do
            total = total + (tonumber(n) or 0)
        end
        for n in lo:gmatch("up%s+to%s+(%d+)%s+additional%s+totems?%s+summoned") do
            total = total + (tonumber(n) or 0)
        end
    end
    return math.floor(total + 0.5)
end

-- Strict PoB2 delta grading (ZERO ilvl penalty!):
-- v8.0: Rebalanced survival weights (0.65 EHP / 0.50 MaxHit), composite >= 2.0 invariant for UPGRADE,
-- Boots MS drop trap, One-Shot Max Hit collapse guard, DPS Weapon regression guard (excl. Shield/Focus/Sceptre),
-- Spirit & +Max Totems value bonus, Mana/OOM cliff guards, and Unparsed mod vendor-protection guard.
local function grade_delta(dpsPct, bossPct, ehpPct, worstMaxPct, slotName, flags)
    flags = type(flags) == "table" and flags or {}
    local effEhp = (flags.effEhpFallbackPct ~= nil) and flags.effEhpFallbackPct or ehpPct
    local effDps = bossPct and ((dpsPct * 0.65) + (bossPct * 0.35)) or dpsPct
    local composite = (effDps * 1.0) + (effEhp * 0.65) + (worstMaxPct * 0.50)

    local baseSlot = (slotName or ""):gsub(" Swap$", ""):gsub(" Set 3$", "")
    local isDefensiveOffhand = (flags.isDefensiveOffhand == true)
    local isWeapon = (baseSlot == "Weapon 1" or baseSlot == "Weapon 2") and (not isDefensiveOffhand)
    local isBoots = (flags.isBoots == true) or (baseSlot == "Boots")

    local msDelta = safe_num(flags.moveSpeedDeltaPct, 0)
    local bootsMsDrop = isBoots and (-msDelta) or 0
    if isBoots and msDelta ~= 0 then
        composite = composite + (msDelta * 0.4)
    end

    local spiritBonus = safe_num(flags.spiritGainBonus, 0)
    if spiritBonus > 0 then
        composite = composite + spiritBonus
    end
    local totemBonus = safe_num(flags.totemLimitBonus, 0)
    if totemBonus > 0 then
        composite = composite + totemBonus
    end

    local hasHardBlocker = (flags.hasLevelBlocker == true)
        or (flags.hasAttrBlocker == true)
        or (flags.hasSpiritBlocker == true)
        or (flags.hasManaBlocker == true)
        or (flags.disablesMainSkill == true)
        or (flags.unreservedLifeZero == true)
        or (flags.hasLimitBlocker == true)

    if hasHardBlocker then
        return "BLOCKED", round_n(composite - 100.0, 2), nil
    end

    local resPenalty = safe_num(flags.resPenalty, 0)
    if resPenalty > 0 then
        composite = composite - resPenalty
    elseif flags.breaksResistCap == true then
        composite = composite - 12.0
    end

    local tradeoffWarning = nil
    local verdict = "SIDEGRADE"
    if composite <= -8.0 then
        verdict = "DOWNGRADE"
    elseif isWeapon and effDps <= -1.5 and totemBonus <= 0 then
        local sigSurvival = (effEhp >= 6.0 or worstMaxPct >= 6.0) and composite >= -4.0 and effDps > -15.0
        verdict = sigSurvival and "SIDEGRADE" or "DOWNGRADE"
    elseif effDps >= 4.0 and effEhp <= -25.0 then
        -- Severe survival trade-off: NEVER fall through to UPGRADE!
        verdict = (composite >= -3.0) and "DPS_UPGRADE" or "SIDEGRADE"
        tradeoffWarning = string.format("Severe survival trade-off (%.1f%% EHP for %+.1f%% DPS)", effEhp, effDps)
    elseif (effEhp >= 4.0 or worstMaxPct >= 6.0) and effDps <= -15.0 then
        -- Severe DPS trade-off: NEVER fall through to UPGRADE!
        verdict = (composite >= -3.0) and "SURVIVAL_UPGRADE" or "SIDEGRADE"
        tradeoffWarning = string.format("Severe DPS trade-off (%.1f%% DPS for %+.1f%% EHP)", effDps, effEhp)
    elseif effDps >= 4.0 and effEhp <= -3.0 and composite >= -3.0 then
        verdict = "DPS_UPGRADE"
    elseif (effEhp >= 4.0 or worstMaxPct >= 6.0) and effDps <= -3.0 and composite >= -3.0 then
        verdict = "SURVIVAL_UPGRADE"
    elseif composite >= 6.0 or (composite >= 2.0 and ((effDps >= 3.5 and effEhp >= -2.5) or (effEhp >= 4.0 and effDps >= -2.5))) then
        verdict = "UPGRADE"
    elseif composite <= -4.0 or (composite <= -2.5 and effDps <= 0.5 and effEhp <= -3.0 and worstMaxPct <= 0.5) then
        verdict = "DOWNGRADE"
    end

    -- Hard invariant: NEVER emit UPGRADE when composite < 2.0!
    if verdict == "UPGRADE" and composite < 2.0 then
        verdict = "SIDEGRADE"
    end

    -- Weapon DPS regression post-guard: actual DPS weapons with effDps <= -1.5 NEVER stamp UPGRADE or SURVIVAL_UPGRADE!
    if isWeapon and effDps <= -1.5 and totemBonus <= 0 then
        if verdict == "UPGRADE" or verdict == "SURVIVAL_UPGRADE" then
            local sigSurvival = (effEhp >= 6.0 or worstMaxPct >= 6.0) and composite >= -4.0 and effDps > -15.0
            verdict = sigSurvival and "SIDEGRADE" or "DOWNGRADE"
        end
    end

    if flags.breaksResistCap == true and verdict == "UPGRADE" then
        if effDps >= 4.0 then
            verdict = "DPS_UPGRADE"
        else
            verdict = "SIDEGRADE"
        end
    end

    -- Boots Movement Speed Trap: losing >= 10% MS on Boots caps at SIDEGRADE (or DOWNGRADE if composite < -4.0)
    if bootsMsDrop >= 10.0 then
        if composite < -4.0 then
            verdict = "DOWNGRADE"
        elseif verdict == "UPGRADE" or verdict == "DPS_UPGRADE" or verdict == "SURVIVAL_UPGRADE" then
            verdict = "SIDEGRADE"
        end
    end

    -- One-Shot Max Hit Collapse Guard: worstMaxPct <= -12.0 blocks UPGRADE -> SIDEGRADE (or DOWNGRADE if composite < -5.0)
    if worstMaxPct <= -12.0 then
        if composite < -5.0 then
            verdict = "DOWNGRADE"
        elseif verdict == "UPGRADE" or verdict == "SURVIVAL_UPGRADE" then
            verdict = "SIDEGRADE"
        elseif worstMaxPct <= -20.0 and verdict == "DPS_UPGRADE" and composite < 2.0 then
            verdict = "SIDEGRADE"
        end
    end

    -- Severe Mana Drain (OOM cliff) guard: warn always, and cap modest upgrades (< +20% DPS) at SIDEGRADE
    -- (massive >= +20% DPS upgrades keep UPGRADE/DPS_UPGRADE with the bold OOM risk warning!)
    if flags.hasSevereManaDrain == true and effDps < 20.0 and (verdict == "UPGRADE" or verdict == "DPS_UPGRADE" or verdict == "SURVIVAL_UPGRADE") then
        verdict = "SIDEGRADE"
    end

    -- Unparsed Mod Verdict Guard: never stamp authoritative red DOWNGRADE when unparsed mods may carry value
    local upCnt = safe_u32(flags.unparsedCnt or 0)
    local unparsedGuardActive = (upCnt >= 2) or (upCnt >= 1 and flags.isUniqueOrSpecial == true)
    if unparsedGuardActive and verdict == "DOWNGRADE" then
        verdict = "SIDEGRADE"
    end

    return verdict, round_n(composite, 2), tradeoffWarning
end

local function weapon_slot_for_set(baseSlot, ws)
    if ws == 2 then return baseSlot .. " Swap" end
    if ws == 3 then return baseSlot .. " Set 3" end
    return baseSlot
end

local function weapon_set_of_slot_name(slotName)
    if type(slotName) ~= "string" then return nil end
    if not slotName:find("^Weapon %d") then return nil end
    if slotName:find(" Swap$") then return 2 end
    if slotName:find(" Set 3$") then return 3 end
    return 1
end

local function get_skill_group_weapon_set(b, idx)
    local sg = b and b.skillsTab and b.skillsTab.socketGroupList and b.skillsTab.socketGroupList[idx]
    if not sg then return 1, true end
    local inAll = (b.skillsTab.IsSocketGroupInAllWeaponSets and b.skillsTab:IsSocketGroupInAllWeaponSets(sg))
        or (sg.set1 ~= false and sg.set2 ~= false)
    if sg.set1 == false and sg.set2 == true and sg.set3 ~= true then
        return 2, false
    elseif sg.set1 == false and sg.set2 == false and sg.set3 == true then
        return 3, false
    elseif sg.set1 == true and sg.set2 == false and sg.set3 ~= true then
        return 1, false
    end
    if b.skillsTab.GetSocketGroupWeaponSet then
        local okWs, ws = pcall(function() return b.skillsTab:GetSocketGroupWeaponSet(sg) end)
        if okWs and type(ws) == "number" and ws >= 1 and ws <= 3 then
            return ws, inAll
        end
    end
    return 1, inAll
end

local function has_active_weapon_set(b, ws)
    if ws < 1 or ws > 3 then return false end
    for idx, sg in ipairs((b and b.skillsTab and b.skillsTab.socketGroupList) or {}) do
        if sg and sg.enabled ~= false then
            local sgWs, inAll = get_skill_group_weapon_set(b, idx)
            if sgWs == ws and not inAll then
                return true
            end
        end
    end
    local s1 = b and b.itemsTab and b.itemsTab.slots and b.itemsTab.slots[weapon_slot_for_set("Weapon 1", ws)]
    local s2 = b and b.itemsTab and b.itemsTab.slots and b.itemsTab.slots[weapon_slot_for_set("Weapon 2", ws)]
    local has1 = s1 and s1.selItemId and s1.selItemId > 0
    local has2 = s2 and s2.selItemId and s2.selItemId > 0
    if not has1 and not has2 then return false end
    if ws == 2 and ARC_BRIDGE.state.mirroredSwapSlots == true then
        local m1 = b.itemsTab.slots["Weapon 1"]
        local m2 = b.itemsTab.slots["Weapon 2"]
        local same1 = (not has1) or (m1 and m1.selItemId == s1.selItemId)
        local same2 = (not has2) or (m2 and m2.selItemId == s2.selItemId)
        if same1 and same2 then
            return false
        end
    end
    return true
end

local function find_skill_for_weapon_set(b, ws, bossIdx)
    if not b or not b.skillsTab or not b.skillsTab.socketGroupList then return nil end
    if bossIdx then
        local bWs, bInAll = get_skill_group_weapon_set(b, bossIdx)
        if bWs == ws or bInAll then
            return bossIdx
        end
    end
    for idx, sg in ipairs(b.skillsTab.socketGroupList) do
        if sg and sg.enabled ~= false and type(sg.gemList) == "table" and #sg.gemList > 0 then
            local sgWs, inAll = get_skill_group_weapon_set(b, idx)
            if sgWs == ws and not inAll then
                return idx
            end
        end
    end
    return nil
end

local function get_valid_candidate_slots(b, item, explicitSlot)
    local clearWs = get_skill_group_weapon_set(b, ARC_BRIDGE.state.clearSkillIndex or b.mainSocketGroup or 1)
    local wepSetCount = 2
    if b.itemsTab and type(b.itemsTab.GetWeaponSetCount) == "function" then
        local okWsc, wsc = pcall(function() return b.itemsTab:GetWeaponSetCount() end)
        if okWsc and type(wsc) == "number" and wsc >= 1 then
            wepSetCount = wsc
        end
    end

    local function is_valid(slotName)
        local s = slotName and b.itemsTab.slots[slotName]
        if not s or s.inactive then return false end
        if s.weaponSet and s.weaponSet > wepSetCount then return false end
        if s.parentSlot and s.parentSlot.weaponSet and s.parentSlot.weaponSet ~= clearWs then return false end
        -- Gate conditional slots (Ring 3 / Unseen Hand, Charm 4..6, Prospero's Coins, etc.) via slot.shown()
        if not s.weaponSet and type(s.shown) == "function" then
            local okShown, shown = pcall(s.shown)
            if okShown and not shown then return false end
        end
        local ok, valid = pcall(function() return b.itemsTab:IsItemValidForSlot(item, slotName) end)
        return ok and valid == true
    end

    if explicitSlot then
        if is_valid(explicitSlot) then
            return { explicitSlot }
        end
        return {}
    end

    local probeOrder = {}
    local subType = item.base and item.base.subType or ""
    if item.type == "Ring" then
        probeOrder = { "Ring 1", "Ring 2", "Ring 3" }
    elseif item.type == "Flask" then
        probeOrder = { "Flask 1", "Flask 2" }
    elseif item.type == "Charm" then
        probeOrder = { "Charm 1", "Charm 2", "Charm 3", "Charm 4", "Charm 5", "Charm 6" }
    elseif subType == "Transcendent Arm" then
        probeOrder = { "Arm 1", "Arm 2" }
    elseif subType == "Transcendent Leg" then
        probeOrder = { "Leg 1", "Leg 2" }
    elseif item.type == "Prospero's Coin" then
        probeOrder = { "Prospero's Coin 1", "Prospero's Coin 2" }
    elseif item.type == "Jewel" then
        local treeJewels = {}
        local itemJewels = {}
        for sName, slot in pairs(b.itemsTab.slots or {}) do
            if type(sName) == "string" and not slot.inactive then
                if slot.nodeId and b.spec and b.spec.allocNodes and b.spec.allocNodes[slot.nodeId] then
                    treeJewels[#treeJewels + 1] = { name = sName, nodeId = slot.nodeId }
                elseif sName:find("Jewel Socket", 1, true) then
                    itemJewels[#itemJewels + 1] = sName
                end
            end
        end
        table.sort(treeJewels, function(a, c) return a.nodeId < c.nodeId end)
        table.sort(itemJewels)
        for _, tj in ipairs(treeJewels) do
            probeOrder[#probeOrder + 1] = tj.name
        end
        for _, ij in ipairs(itemJewels) do
            probeOrder[#probeOrder + 1] = ij
        end
    elseif item.type == "Shield" or item.type == "Focus" or item.type == "Quiver" or item.type == "Buckler" then
        probeOrder = { weapon_slot_for_set("Weapon 2", clearWs) }
        if clearWs ~= 2 and wepSetCount >= 2 and has_active_weapon_set(b, 2) then
            probeOrder[#probeOrder + 1] = "Weapon 2 Swap"
        elseif clearWs ~= 1 and has_active_weapon_set(b, 1) then
            probeOrder[#probeOrder + 1] = "Weapon 2"
        end
    elseif item.base and (item.base.weapon or item.type == "Wand" or item.type == "Sceptre" or item.type == "Staff" or item.type == "Talisman" or item.type == "Trap") then
        probeOrder = { weapon_slot_for_set("Weapon 1", clearWs), weapon_slot_for_set("Weapon 2", clearWs) }
        if clearWs ~= 2 and wepSetCount >= 2 and has_active_weapon_set(b, 2) then
            probeOrder[#probeOrder + 1] = "Weapon 1 Swap"
            probeOrder[#probeOrder + 1] = "Weapon 2 Swap"
        elseif clearWs ~= 1 and has_active_weapon_set(b, 1) then
            probeOrder[#probeOrder + 1] = "Weapon 1"
            probeOrder[#probeOrder + 1] = "Weapon 2"
        end
    else
        local primary = item:GetPrimarySlot()
        if primary then probeOrder = { primary } end
    end

    local validSlots = {}
    for _, sName in ipairs(probeOrder) do
        if is_valid(sName) then
            validSlots[#validSlots + 1] = sName
        end
    end
    return validSlots
end

local function mode_weights_lua(mode)
    local m = (opt_str(mode) or "balanced"):lower()
    if m == "dps" or m == "max_dps" then
        return 1.8, 0.25, 0.15
    elseif m == "survival" or m == "ehp" then
        return 0.25, 1.5, 1.2
    end
    return 1.0, 0.65, 0.50
end

local function req_source_label(src)
    if type(src) ~= "table" then return "equipped gear/gems" end
    if src.sourceItem then
        return src.sourceItem.title or src.sourceItem.name or src.sourceItem.baseName or "item"
    end
    if src.sourceGem then
        return src.sourceGem.nameSpec or "gem"
    end
    return tostring(src.source or "gear/gems")
end

-- v8.0: Resolve Boss skill repSlot AND weaponSet for Set I / Set II swaps so Set II Boss weapons
-- evaluate cleanly against Set II without diluting Set I upgrades with 0% cross-set deltas!
local function resolve_boss_rep_slot(b, slotName, bossIdx)
    if not bossIdx then return slotName, false, nil end
    local slotWs = weapon_set_of_slot_name(slotName)
    if not slotWs then
        return slotName, true, nil
    end
    local bossWs, bossInAll = get_skill_group_weapon_set(b, bossIdx)
    if bossWs == slotWs then
        return slotName, true, slotWs
    end
    if bossInAll and (slotWs == 1 or slotWs == 2) then
        return slotName, true, slotWs
    end
    local baseSlot = slotName:gsub(" Swap$", ""):gsub(" Set 3$", "")
    local targetBossSlot = weapon_slot_for_set(baseSlot, bossWs)
    local sCur = b.itemsTab.slots[slotName]
    local sBoss = b.itemsTab.slots[targetBossSlot]
    local isMirrored = sCur and sBoss and (
        (sCur.selItemId and sCur.selItemId > 0 and sCur.selItemId == sBoss.selItemId)
        or (ARC_BRIDGE.state.mirroredSwapSlots == true and (slotWs == 1 or slotWs == 2) and (bossWs == 1 or bossWs == 2))
    )
    if isMirrored then
        return targetBossSlot, true, bossWs
    end
    return nil, false, nil
end

-- Exact 1:1 mirror of CalcSetup.lua:1264-1296 Weapon 1 / Weapon 2 compatibility matrix
local function check_weapon1_offhand_compat(b, item, slotName, swapEnv)
    if type(slotName) ~= "string" or not slotName:match("^Weapon 1") then
        return false, nil, nil
    end
    local w2SlotName = slotName:gsub("^Weapon 1", "Weapon 2")
    local w2Slot = b.itemsTab.slots[w2SlotName]
    local w2Item = w2Slot and w2Slot.selItemId and b.itemsTab.items[w2Slot.selItemId]
    if not w2Item or not w2Item.base or not item or not item.base or not item.base.type then
        return false, nil, nil
    end
    local repBase = item.base
    local repType = repBase.type
    local offBase = w2Item.base
    local offType = offBase.type or w2Item.type
    local wInfo = b.data and b.data.weaponTypeInfo and b.data.weaponTypeInfo[repType]
    local isTwoHand = (repType ~= "Sceptre") and (
        (repBase.tags and repBase.tags.twohand == true)
        or repType == "Staff"
        or repType == "Talisman"
        or repType == "Trap"
        or repType == "Crossbow"
        or repType == "Bow"
        or (wInfo ~= nil and not wInfo.oneHand)
    )
    local modDB = (swapEnv and swapEnv.player and swapEnv.player.modDB)
        or (b.calcsTab and b.calcsTab.mainEnv and b.calcsTab.mainEnv.player and b.calcsTab.mainEnv.player.modDB)
    local giantsBlood = modDB and modDB:Flag(nil, "GiantsBlood") or false
    local instrumentsOfPower = modDB and modDB:Flag(nil, "InstrumentsOfPower") or false
    local lordOfTheWilds = modDB and modDB:Flag(nil, "LordOfTheWilds") or false
    local arcaneArchery = modDB and modDB:Flag(nil, "ArcaneArchery") or false

    local allowOffHand = false
    if isTwoHand then
        local allowLordOfTheWilds = lordOfTheWilds and repType == "Talisman" and offType == "Sceptre" and w2Item.rarity ~= "UNIQUE" and w2Item.rarity ~= "RELIC"
        local allowInstrumentsOfPower = instrumentsOfPower and repType == "Staff" and repBase.subType ~= "Warstaff" and offType == "Focus"
        local allowGiantsBlood = giantsBlood and offType ~= "Quiver" and (repType == "Two Hand Sword" or repType == "Two Hand Axe" or repType == "Two Hand Mace")
            and (offType == "Shield" or offType == "Buckler" or offType == "Focus" or offType == "Sceptre"
                or (offBase.tags and offBase.tags.one_hand_weapon and offType ~= "Spear")
                or (offBase.tags and (offBase.tags.axe or offBase.tags.mace or offBase.tags.sword)))
        local allowArcaneArchery = arcaneArchery and repType == "Bow" and offType == "Wand"
        local allowQuiver = (repType == "Bow" and offType == "Quiver")
        allowOffHand = allowLordOfTheWilds or allowInstrumentsOfPower or allowGiantsBlood or allowQuiver or allowArcaneArchery
    else
        allowOffHand = (offType == "Shield" or offType == "Buckler" or offType == "Focus" or offType == "Sceptre")
            or (offBase.tags and offBase.tags.one_hand_weapon and repType ~= "Wand" and repType ~= "Sceptre" and offType ~= "Spear")
            or (giantsBlood and offBase.tags and (offBase.tags.axe or offBase.tags.mace or offBase.tags.sword) and repType ~= "Wand" and repType ~= "Sceptre")
    end

    if not allowOffHand then
        local offLabel = w2Item.name or w2Item.baseName or w2SlotName
        if isTwoHand then
            return true, w2Item, "Two-Handed weapon unequips offhand (" .. offLabel .. ")"
        elseif offType == "Quiver" then
            return true, w2Item, "Equipping " .. repType .. " unequips Quiver (" .. offLabel .. ")"
        else
            return true, w2Item, "Equipping " .. repType .. " unequips incompatible offhand (" .. offLabel .. ")"
        end
    end
    return false, w2Item, nil
end

local function find_duplicate_limit1_slot(b, item, targetSlotName)
    if not item then return nil end
    local isLimit1 = (item.limit == 1)
        or (type(item.raw) == "string" and (item.raw:match("\nLimited to:%s*1%f[^%d]") ~= nil or item.raw:match("^Limited to:%s*1%f[^%d]") ~= nil))
    if not isLimit1 then return nil end
    local isTimeless = (item.type == "Jewel") and item.base and (item.base.subType == "Timeless")
    local candKey = isTimeless and "Historic" or (item.title or item.name or ""):lower()
    if candKey == "" then return nil end
    local targetBase = (targetSlotName or ""):gsub(" Swap$", ""):gsub(" Set 3$", "")
    for sName, slot in pairs(b.itemsTab.slots or {}) do
        if sName ~= targetSlotName and not slot.inactive and slot.selItemId and slot.selItemId > 0 then
            local eq = b.itemsTab.items[slot.selItemId]
            if eq then
                local eqIsTimeless = (eq.type == "Jewel") and eq.base and (eq.base.subType == "Timeless")
                local eqKey = eqIsTimeless and "Historic" or (eq.title or eq.name or ""):lower()
                if eqKey == candKey then
                    local sBase = sName:gsub(" Swap$", ""):gsub(" Set 3$", "")
                    if sBase ~= targetBase then
                        return sName
                    end
                end
            end
        end
    end
    return nil
end

-- Real PoB2 swap breakpoint warnings & structured blocker/risk flags (Level, Candidate+Build Attr Reqs
-- with Gemling/Jarngreipr rules, Spirit, Resist Cap Breaks, Chaos Res drop, Max Hit collapse, exact CalcSetup
-- offhand compat, disabled main skill, LifeUnreserved <= 0, ManaUnreserved < 0, OOM cliff, Boots MS,
-- Spirit/+Max Totems value notes, Unparsed mods).
local function collect_swap_warnings(b, item, slotName, baseOut, newOut, baseMetrics, newMetrics, swapEnv, unparsedCnt, baseDpsVal, newDpsVal, baseEnvOverride)
    local warnings = {}
    local flags = {
        hasLevelBlocker = false,
        hasAttrBlocker = false,
        hasSpiritBlocker = false,
        hasManaBlocker = false,
        hasSevereManaDrain = false,
        dropsMaxHit = false,
        breaksResistCap = false,
        unequipsOffhand = false,
        disablesMainSkill = false,
        unreservedLifeZero = false,
        hasLimitBlocker = false,
        spiritGainBonus = 0,
        totemLimitBonus = 0,
        unparsedCnt = safe_u32(unparsedCnt or 0),
        isUniqueOrSpecial = is_unique_or_special_item(item),
    }

    -- 1. Level requirement blocker
    local reqLvl = safe_u32(item.requirements and item.requirements.level)
    local charLvl = safe_u32(b.characterLevel or 1)
    if reqLvl > charLvl then
        flags.hasLevelBlocker = true
        warnings[#warnings + 1] = string.format("Requires Level %d (you are Level %d)", reqLvl, charLvl)
    end

    -- 2. Limit == 1 unique duplicate check across sibling Ring / Jewel / etc. slots
    local dupSlot = find_duplicate_limit1_slot(b, item, slotName)
    if dupSlot then
        flags.hasLimitBlocker = true
        warnings[#warnings + 1] = "Limited to 1 — already equipped in " .. dupSlot
    end

    -- 3. Attribute requirements (Candidate's OWN post-swap reqs + build-wide ReqStr/Dex/Int)
    local modDB = (swapEnv and swapEnv.player and swapEnv.player.modDB)
        or (b.calcsTab and b.calcsTab.mainEnv and b.calcsTab.mainEnv.player and b.calcsTab.mainEnv.player.modDB)
    local ignoreAttrReq = modDB and modDB:Flag(nil, "IgnoreAttributeRequirements") or false
    local gemHighestAttr = modDB and modDB:Flag(nil, "GemAttributeRequirementsSatisfiedByHighestAttribute") or false
    local strSatisfiesMelee = modDB and modDB:Flag(nil, "StrengthSatisfiesMeleeWeaponsAndSkills") or false
    local highestNewAttr = math.max(newMetrics.str or 0, newMetrics.dex or 0, newMetrics.intel or 0)
    local highestBaseAttr = math.max(baseMetrics.str or 0, baseMetrics.dex or 0, baseMetrics.intel or 0)

    if not ignoreAttrReq then
        local baseSlotName = (slotName or ""):gsub(" Swap$", ""):gsub(" Set 3$", "")
        local isWepCand = item.base and (item.base.weapon ~= nil)
        local candIsMelee = isWepCand and b.data and b.data.weaponTypeInfo
            and b.data.weaponTypeInfo[item.base.type] and b.data.weaponTypeInfo[item.base.type].melee == true
        local candReqMult = safe_num(
            isWepCand and (newOut and newOut.GlobalWeaponAttributeRequirements)
                or (newOut and newOut.GlobalItemAttributeRequirements),
            1.0
        )

        local attrChecks = {
            {
                key = "Str", label = "Str",
                have = newMetrics.str, req = newMetrics.reqStr,
                baseHave = baseMetrics.str, baseReq = baseMetrics.reqStr,
                candRaw = safe_u32(item.requirements and (item.requirements.strMod or item.requirements.str)),
            },
            {
                key = "Dex", label = "Dex",
                have = newMetrics.dex, req = newMetrics.reqDex,
                baseHave = baseMetrics.dex, baseReq = baseMetrics.reqDex,
                candRaw = safe_u32(item.requirements and (item.requirements.dexMod or item.requirements.dex)),
            },
            {
                key = "Int", label = "Int",
                have = newMetrics.intel, req = newMetrics.reqInt,
                baseHave = baseMetrics.intel, baseReq = baseMetrics.reqInt,
                candRaw = safe_u32(item.requirements and (item.requirements.intMod or item.requirements.int)),
            },
        }
        for _, ac in ipairs(attrChecks) do
            -- 3a. Candidate item's OWN post-swap attribute requirement (checked regardless of baseDeficit!)
            local candReq = opt_num(newOut and newOut[ac.key .. "RequirementsOn" .. baseSlotName])
            if not candReq then
                candReq = math.floor(ac.candRaw * candReqMult)
            end
            local candEffHave = ac.have
            if strSatisfiesMelee and candIsMelee and ac.key ~= "Str" then
                candEffHave = math.max(candEffHave, newMetrics.str or 0)
            end
            local warnedCandAttr = false
            if candReq > candEffHave then
                flags.hasAttrBlocker = true
                warnedCandAttr = true
                warnings[#warnings + 1] = string.format(
                    "Cannot equip: short -%d %s for this item (have %d / need %d)",
                    candReq - candEffHave, ac.label, candEffHave, candReq
                )
            end

            -- 3b. Build-wide post-swap ReqStr/Dex/Int (with Gemling highest-attr & Jarngreipr rules)
            local srcObj = newOut and newOut["Req" .. ac.key .. "Item"]
            local isSameCandSource = warnedCandAttr and srcObj and srcObj.source == "Item" and srcObj.sourceItem == item
            if not isSameCandSource and ac.req > 0 then
                local effHave = ac.have
                local effBaseHave = ac.baseHave
                if gemHighestAttr and srcObj and (srcObj.source == "Gem" or srcObj.source == "Support Gems") then
                    effHave = highestNewAttr
                    effBaseHave = highestBaseAttr
                end
                if strSatisfiesMelee and ac.key ~= "Str" and srcObj then
                    local srcIsMelee = (srcObj.source == "Item" and srcObj.sourceItem and srcObj.sourceItem.base
                        and srcObj.sourceItem.base.weapon and b.data and b.data.weaponTypeInfo
                        and b.data.weaponTypeInfo[srcObj.sourceItem.base.type]
                        and b.data.weaponTypeInfo[srcObj.sourceItem.base.type].melee == true)
                        or (srcObj.source == "Gem" and srcObj.sourceGem and srcObj.sourceGem.gemData
                            and srcObj.sourceGem.gemData.tags and srcObj.sourceGem.gemData.tags.melee == true)
                    if srcIsMelee then
                        effHave = math.max(effHave, newMetrics.str or 0)
                        effBaseHave = math.max(effBaseHave, baseMetrics.str or 0)
                    end
                end
                if ac.req > effHave then
                    local deficit = ac.req - effHave
                    local baseDeficit = math.max(0, ac.baseReq - effBaseHave)
                    if deficit > baseDeficit or (ac.baseReq <= effBaseHave) then
                        flags.hasAttrBlocker = true
                        local srcName = req_source_label(srcObj)
                        warnings[#warnings + 1] = string.format(
                            "Short -%d %s for %s (have %d / need %d)",
                            deficit, ac.label, srcName, effHave, ac.req
                        )
                    end
                end
            end
        end
    end

    -- 4. Spirit shortfall check
    local strictUnresNew = newMetrics.spiritUnreservedStrict
    local strictUnresBase = baseMetrics.spiritUnreservedStrict
    if strictUnresNew < 0 and strictUnresNew < strictUnresBase then
        flags.hasSpiritBlocker = true
        warnings[#warnings + 1] = string.format("Spirit shortfall (%d unreserved strict) — disables an active Spirit buff!", strictUnresNew)
    elseif newMetrics.spiritUnreserved < 0 and newMetrics.spiritUnreserved < baseMetrics.spiritUnreserved then
        flags.hasSpiritBlocker = true
        warnings[#warnings + 1] = string.format("Spirit shortfall (%d unreserved) — disables an active Spirit buff!", newMetrics.spiritUnreserved)
    elseif newMetrics.spirit < baseMetrics.spirit and (strictUnresNew < 0 or newMetrics.spiritUnreserved < 0) then
        flags.hasSpiritBlocker = true
        warnings[#warnings + 1] = string.format("Drops Spirit by %d (%d unreserved)", newMetrics.spirit - baseMetrics.spirit, math.min(strictUnresNew, newMetrics.spiritUnreserved))
    end

    -- 5. Resistance cap breaks (Fire/Cold/Light + non-CI Chaos)
    local isCI = (newOut and newOut.ChaosInoculation == true)
        or (baseOut and baseOut.ChaosInoculation == true)
        or (newMetrics.life == 1 and newMetrics.chaosRes >= 100)
    local resChecks = {
        { name = "Fire", bVal = baseMetrics.fireRes, nVal = newMetrics.fireRes, bCap = baseMetrics.fireResMax, nCap = newMetrics.fireResMax, allowBelowDrop = true },
        { name = "Cold", bVal = baseMetrics.coldRes, nVal = newMetrics.coldRes, bCap = baseMetrics.coldResMax, nCap = newMetrics.coldResMax, allowBelowDrop = true },
        { name = "Lightning", bVal = baseMetrics.lightRes, nVal = newMetrics.lightRes, bCap = baseMetrics.lightResMax, nCap = newMetrics.lightResMax, allowBelowDrop = true },
    }
    if not isCI then
        resChecks[#resChecks + 1] = {
            name = "Chaos", bVal = baseMetrics.chaosRes, nVal = newMetrics.chaosRes,
            bCap = baseMetrics.chaosResMax, nCap = newMetrics.chaosResMax, allowBelowDrop = false,
        }
    end
    local totalResPenalty = 0.0
    for _, rc in ipairs(resChecks) do
        if rc.bVal >= rc.bCap and rc.nVal < rc.nCap then
            flags.breaksResistCap = true
            local capDeficit = rc.nCap - rc.nVal
            totalResPenalty = totalResPenalty + math.max(12.0, math.min(24.0, capDeficit * 0.50))
            warnings[#warnings + 1] = string.format("Breaks %s Resistance cap (%d%% → %d%%)", rc.name, rc.bVal, rc.nVal)
        elseif rc.allowBelowDrop and rc.bVal < rc.bCap and (rc.nVal - rc.bVal) <= -10 then
            flags.breaksResistCap = true
            local dropAmt = rc.bVal - rc.nVal
            totalResPenalty = totalResPenalty + math.min(20.0, dropAmt * 0.40)
            warnings[#warnings + 1] = string.format("Drops %s Resistance (%d%% → %d%%, below %d%% cap)", rc.name, rc.bVal, rc.nVal, rc.nCap)
        end
    end
    flags.resPenalty = math.min(28.0, totalResPenalty)
    if not isCI then
        local chaosDelta = (newMetrics.chaosRes or 0) - (baseMetrics.chaosRes or 0)
        local alreadyWarnedChaosCap = (baseMetrics.chaosRes >= baseMetrics.chaosResMax and newMetrics.chaosRes < newMetrics.chaosResMax)
        if chaosDelta <= -20 and not alreadyWarnedChaosCap then
            warnings[#warnings + 1] = "Chaos Res drops " .. tostring(math.floor(chaosDelta)) .. "%"
        end
    end

    -- 6. Weapon 1 / Weapon 2 offhand compatibility (mirrors CalcSetup.lua:1264-1296 1:1!)
    local unequipsOff, _, offMsg = check_weapon1_offhand_compat(b, item, slotName, swapEnv)
    if unequipsOff then
        flags.unequipsOffhand = true
        if offMsg then
            warnings[#warnings + 1] = offMsg
        end
    end

    -- 7. Disabled main skill detection (weapon mismatch / disableReason / DPS collapses to 0)
    local mainSkillNew = swapEnv and swapEnv.player and swapEnv.player.mainSkill
    local disableReason = mainSkillNew and mainSkillNew.disableReason
    local effBaseEnv = baseEnvOverride or ARC_BRIDGE.state.mainEnv
    local baseMainSkill = effBaseEnv and effBaseEnv.player and effBaseEnv.player.mainSkill
    local baseDisableReason = baseMainSkill and baseMainSkill.disableReason
    local itemLabel = item.type or (item.base and item.base.type) or item.baseName or "item"
    if (disableReason and disableReason ~= "" and (not baseDisableReason or baseDisableReason == ""))
        or ((baseDpsVal or 0) > 0.1 and (newDpsVal or 0) <= 0.01)
    then
        flags.disablesMainSkill = true
        if disableReason and disableReason ~= "" then
            warnings[#warnings + 1] = string.format("Main skill cannot be used with %s (%s)", itemLabel, disableReason)
        else
            warnings[#warnings + 1] = string.format("Main skill cannot be used with %s", itemLabel)
        end
    end

    -- 8. Unreserved Life <= 0, Unreserved Mana < 0 (hard blocker!), and OOM Cliff drain check
    if newOut and newOut.LifeUnreserved ~= nil then
        local newLifeUnres = safe_num(newOut.LifeUnreserved, newMetrics.life)
        local baseLifeUnres = safe_num(baseOut and baseOut.LifeUnreserved, baseMetrics.life)
        if newLifeUnres <= 0 and baseLifeUnres > 0 then
            flags.unreservedLifeZero = true
            warnings[#warnings + 1] = string.format("Unreserved Life drops to %d — build cannot survive!", math.floor(newLifeUnres + 0.5))
        end
    end
    local newManaUnres = (newOut and newOut.ManaUnreserved ~= nil)
        and safe_num(newOut.ManaUnreserved, newMetrics.mana)
        or safe_num(newMetrics.manaUnreserved, newMetrics.mana)
    local baseManaUnres = (baseOut and baseOut.ManaUnreserved ~= nil)
        and safe_num(baseOut.ManaUnreserved, baseMetrics.mana)
        or safe_num(baseMetrics.manaUnreserved, baseMetrics.mana)
    if newManaUnres < 0 and (baseManaUnres >= 0 or newManaUnres < baseManaUnres) then
        flags.hasManaBlocker = true
        warnings[#warnings + 1] = string.format("Unreserved Mana shortfall (%d) — disables reserved skills!", math.floor(newManaUnres + 0.5))
    end
    local baseManaNet = safe_num(baseMetrics.manaSustainNet, 0)
    local afterManaNet = safe_num(newMetrics.manaSustainNet, 0)
    if (baseManaNet - afterManaNet) >= 35.0 and afterManaNet < -10.0 then
        flags.hasSevereManaDrain = true
        warnings[#warnings + 1] = "Severe mana drain (" .. tostring(math.floor(afterManaNet)) .. "/s — OOM risk)"
    end

    -- 9. One-Shot Max Hit collapse warning (worstMaxPct <= -12%)
    local worstMaxPctWarn = compute_pct_delta(baseMetrics.worstMaxHit, newMetrics.worstMaxHit)
    if (baseMetrics.worstMaxHit or 0) > 0 and worstMaxPctWarn <= -12.0 then
        flags.dropsMaxHit = true
        warnings[#warnings + 1] = "Max hit drops " .. tostring(math.floor(worstMaxPctWarn)) .. "% (higher one-shot risk)"
    end

    -- 10. Boots Movement Speed loss warning
    local msDelta = round_n((newMetrics.moveSpeedPct or 0) - (baseMetrics.moveSpeedPct or 0), 1)
    if slotName == "Boots" and msDelta <= -10.0 then
        warnings[#warnings + 1] = string.format("Loses %.0f%% Movement Speed", math.abs(msDelta))
    end

    -- 11. Spirit & +Max Totems value guard (builds with active Minions / Totems / Spirit buffs)
    local hasSpiritOrMinion, hasTotem = detect_build_spirit_minion_totem_flags(b, baseOut, baseMetrics)
    local deltaSpirit = math.floor(((newMetrics.spirit or 0) - (baseMetrics.spirit or 0)) + 0.5)
    if deltaSpirit >= 15 and (hasSpiritOrMinion or hasTotem) then
        flags.spiritGainBonus = math.min(12.0, deltaSpirit * 0.25)
        warnings[#warnings + 1] = "+" .. tostring(deltaSpirit) .. " Spirit (extra minion/aura capacity)"
    end
    if hasTotem then
        local eqSlot = b.itemsTab and b.itemsTab.slots and b.itemsTab.slots[slotName]
        local eqIt = eqSlot and eqSlot.selItemId and b.itemsTab.items[eqSlot.selItemId]
        local totemOutDelta = math.floor((safe_num(newOut and newOut.ActiveTotemLimit, 0) - safe_num(baseOut and baseOut.ActiveTotemLimit, 0)) + 0.5)
        local totemItemDelta = item_bonus_totem_limit(item) - item_bonus_totem_limit(eqIt)
        local totemDelta = math.max(totemOutDelta, totemItemDelta)
        if totemDelta >= 1 then
            flags.totemLimitBonus = 14.0 * math.min(totemDelta, 2)
            warnings[#warnings + 1] = "+" .. tostring(totemDelta) .. " Max Totems"
        end
    end

    -- 12. Unparsed mods warning (prepend vendor-protection warning when guard is active!)
    local upCnt = flags.unparsedCnt
    if upCnt >= 2 or (upCnt >= 1 and flags.isUniqueOrSpecial == true) then
        table.insert(warnings, 1, string.format("%d mod(s) not simulated by PoB2 — verify manually before vendoring", upCnt))
    elseif upCnt > 0 then
        warnings[#warnings + 1] = string.format("%d mod(s) not simulated by PoB2 — verify manually", upCnt)
    end

    return warnings, flags
end

-- C5 fix: Two-handed bases (including Spell Staves with base.weapon == nil) get 2 natural sockets!
local function max_natural_sockets(b, item)
    if not item or not item.base then return 0 end
    local okT, baseType = pcall(function() return item:GetSocketedAugmentTypes() end)
    if not okT or not baseType then return 0 end
    local t = item.type or ""
    if t == "Body Armour" or t == "Staff" then return 2 end
    if item.base.tags and item.base.tags.twohand then return 2 end
    if item.base.weapon then
        local wInfo = b.data and b.data.weaponTypeInfo and b.data.weaponTypeInfo[t]
        if wInfo and not wInfo.oneHand then return 2 end
        return 1
    end
    if t == "Helmet" or t == "Gloves" or t == "Boots" or t == "Shield" or t == "Focus" or t == "Wand" or t == "Sceptre" then
        return 1
    end
    return 0
end

local function item_uses_soul_core(b, item)
    if not item or type(item.runes) ~= "table" or not b or not b.data or not b.data.itemMods or not b.data.itemMods.Runes then
        return false
    end
    for _, rn in ipairs(item.runes) do
        if type(rn) == "string" and rn ~= "" and rn ~= "None" then
            local rd = b.data.itemMods.Runes[rn]
            if type(rd) == "table" then
                for _, sm in pairs(rd) do
                    if type(sm) == "table" and sm.type == "SoulCore" then
                        return true
                    end
                end
            end
        end
    end
    return false
end

local function rune_limit_key(b, item, runeName)
    local runeData = b.data and b.data.itemMods and b.data.itemMods.Runes and b.data.itemMods.Runes[runeName]
    if not runeData then return runeName, 0 end
    local baseType, specificType = nil, nil
    if item and item.base then
        local okT, bt, st = pcall(function() return item:GetSocketedAugmentTypes() end)
        if okT then baseType, specificType = bt, st end
    end
    local slotMod = (specificType and runeData[specificType]) or (baseType and runeData[baseType])
    if not slotMod then
        for _, v in pairs(runeData) do
            if type(v) == "table" then slotMod = v; break end
        end
    end
    local lim = slotMod and opt_num(slotMod.limit) or 0
    local lid = (slotMod and opt_str(slotMod.limitId)) or runeName
    return lid, lim
end

-- C5 fix: Count character-wide augment limits (including shared limitId like "AncientAugment") across all active slots!
local function collect_equipped_augment_limits(b, excludeSlotName)
    local counts = {}
    local activeMainSlots = {
        "Weapon 1", "Weapon 2", "Helmet", "Body Armour", "Gloves", "Boots",
        "Amulet", "Ring 1", "Ring 2", "Ring 3", "Belt"
    }
    for _, sName in ipairs(activeMainSlots) do
        if sName ~= excludeSlotName then
            local slot = b.itemsTab.slots[sName]
            local it = slot and slot.selItemId and b.itemsTab.items[slot.selItemId]
            if it and type(it.runes) == "table" then
                for _, rn in ipairs(it.runes) do
                    if type(rn) == "string" and rn ~= "" and rn ~= "None" then
                        local lkey = rune_limit_key(b, it, rn)
                        counts[lkey] = (counts[lkey] or 0) + 1
                    end
                end
            end
        end
    end
    return counts
end

-- C5 + v7.2 P1-3 fix: Gathers BOTH runeData[baseType] and runeData[specificType],
-- checks truthy canSocketInUniqueItems/canSocketInCorruptedSanctified/canSocketInJewellery,
-- enforces SocketedSoulCoresOnly/SocketedRunesOnly, tracks limitId, AND gates SoulCore entries
-- (ModRunes.lua has levelReq=nil on all 104 Soul Cores) to charLevel >= 45 unless equipped item uses a Soul Core!
local function list_applicable_runes(b, item, charLevel, runesAndSoulCoresOnly, allowLowLevelSoulCores)
    if not item or not item.base or not b.data or not b.data.itemMods or not b.data.itemMods.Runes then
        return {}
    end
    local okT, baseType, specificType = pcall(function() return item:GetSocketedAugmentTypes() end)
    if not okT or (not baseType and not specificType) then return {} end

    local onlyAugType = nil
    if item.baseModList then
        if item.baseModList:Flag(nil, "SocketedSoulCoresOnly") then
            onlyAugType = "SoulCore"
        elseif item.baseModList:Flag(nil, "SocketedRunesOnly") then
            onlyAugType = "Rune"
        end
    end
    local isUnique = (item.rarity == "UNIQUE" or item.rarity == "RELIC")
    local isJewellery = (item.type == "Ring" or item.type == "Amulet" or item.type == "Belt")
    local isCorruptedOrSanctified = (item.corrupted == true or item.sanctified == true)

    local bestByTemplate = {}
    local soulCoreTypes = item.socketedSoulCoreTypes or {}

    for runeName, runeData in pairs(b.data.itemMods.Runes) do
        local gathered = {}
        if baseType and runeData[baseType] then
            gathered[#gathered + 1] = runeData[baseType]
        end
        if specificType and specificType ~= baseType and runeData[specificType] then
            gathered[#gathered + 1] = runeData[specificType]
        end
        for scType in pairs(soulCoreTypes) do
            if scType ~= baseType and scType ~= specificType and runeData[scType] and runeData[scType].type == "SoulCore" then
                gathered[#gathered + 1] = runeData[scType]
            end
        end

        if #gathered > 0 then
            local lines = {}
            local numScore = 0
            local augType = "Rune"
            local reqLvl = 0
            local lim = 0
            local limitId = nil
            local isSocketBound = false
            local eligible = true

            for _, slotMod in ipairs(gathered) do
                if type(slotMod) == "table" then
                    if slotMod.type then augType = slotMod.type end
                    local rL = safe_u32(slotMod.levelReq or 0)
                    if rL > reqLvl then reqLvl = rL end
                    local lV = opt_num(slotMod.limit) or 0
                    if lV > 0 and (lim == 0 or lV < lim) then lim = lV end
                    if opt_str(slotMod.limitId) then limitId = slotMod.limitId end
                    if slotMod.isSocketBound then isSocketBound = true end
                    -- ItemsTab.lua:2427 checks truthiness (ModRunes.lua omits disallowed keys -> nil!)
                    if isUnique and not slotMod.canSocketInUniqueItems then eligible = false end
                    if isJewellery and not slotMod.canSocketInJewellery then eligible = false end
                    if isCorruptedOrSanctified and not slotMod.canSocketInCorruptedSanctified then eligible = false end
                    for _, l in ipairs(slotMod) do
                        if type(l) == "string" and l:match("%S") then
                            lines[#lines + 1] = l
                            for n in l:gmatch("(%d+%.?%d*)") do
                                numScore = numScore + (tonumber(n) or 0)
                            end
                        end
                    end
                end
            end

            -- P1-3: Gate SoulCore entries to charLevel >= 45 unless equipped item already uses a Soul Core
            if augType == "SoulCore" and onlyAugType ~= "SoulCore" and not allowLowLevelSoulCores and charLevel < 45 then
                eligible = false
            end

            local typeOk = ((not runesAndSoulCoresOnly) or (augType == "Rune" or augType == "SoulCore"))
                and ((not onlyAugType) or (augType == onlyAugType))
            if eligible and typeOk and reqLvl <= charLevel and #lines > 0 then
                local summary = table.concat(lines, " / ")
                local tpl = summary:lower():gsub("%d+%.?%d*", "#")
                local lKey = limitId or runeName
                local limTag = (lim > 0) and ("L:" .. lKey) or "U"
                local groupKey = augType .. "|" .. limTag .. "|" .. tpl
                local prev = bestByTemplate[groupKey]
                if not prev or numScore > prev.numScore or (numScore == prev.numScore and reqLvl < prev.levelReq) then
                    bestByTemplate[groupKey] = {
                        name = runeName,
                        augmentType = augType,
                        limit = lim,
                        limitKey = lKey,
                        isSocketBound = isSocketBound,
                        levelReq = reqLvl,
                        modSummary = summary,
                        numScore = numScore,
                    }
                end
            end
        end
    end

    local out = {}
    for _, v in pairs(bestByTemplate) do
        out[#out + 1] = v
    end
    table.sort(out, function(a, b2)
        if a.augmentType ~= b2.augmentType then
            if a.augmentType == "Rune" then return true end
            if b2.augmentType == "Rune" then return false end
        end
        return a.name < b2.name
    end)
    return out
end

-- Run a single non-mutating PoB2 override pass (identical to Calcs.lua:134-146) returning BOTH
-- `output` and the fresh post-swap `env` so `evaluate_item_in_slot` computes true post-swap
-- manaCost / manaCostPerSec / spiritReservedStrict without ever touching `b.itemsTab`!
local function run_calc_with_env(b, override, useFull, skipEHP)
    local calcsMod = b and b.calcsTab and b.calcsTab.calcs
    if calcsMod and type(calcsMod.initEnv) == "function" and type(calcsMod.perform) == "function" then
        local swapEnv, cachedPlayerDB, cachedEnemyDB, cachedMinionDB = calcsMod.initEnv(b, "CALCULATOR", override)
        swapEnv.triggerSourceCache = {}
        calcsMod.perform(swapEnv, skipEHP)
        if useFull and type(calcsMod.calcFullDPS) == "function" then
            local fullDPS = calcsMod.calcFullDPS(b, "CALCULATOR", override, {
                cachedPlayerDB = cachedPlayerDB,
                cachedEnemyDB = cachedEnemyDB,
                cachedMinionDB = cachedMinionDB,
                env = nil,
                triggerSourceCache = swapEnv.triggerSourceCache,
            })
            if fullDPS and fullDPS.skills and #fullDPS.skills > 0 then
                swapEnv.player.output.SkillDPS = fullDPS.skills
                swapEnv.player.output.FullDPS = fullDPS.combinedDPS
                swapEnv.player.output.FullDotDPS = fullDPS.TotalDotDPS
            end
        end
        return swapEnv.player.output, swapEnv
    end
    local out = ARC_BRIDGE.state.calcFunc(override, useFull, nil, skipEHP)
    return out, nil
end

local function is_infinite_ehp(rawVal, metricVal)
    if type(rawVal) == "number" and (rawVal == math.huge or rawVal >= 1e8 or rawVal ~= rawVal) then
        return true
    end
    if type(metricVal) == "number" and metricVal >= 1e8 then
        return true
    end
    return false
end

local function compute_defensive_pool(m, rawOut)
    local life = math.max(0, safe_num(m and m.life, 0))
    local es = math.max(0, safe_num(m and m.energyShield, 0))
    local ward = math.max(0, safe_num(m and m.ward, safe_num(rawOut and rawOut.Ward, 0)))
    local hasMoM = (m and m.hasMoM == true)
        or (rawOut and (
            safe_num(rawOut.sharedMindOverMatter, 0) > 0
            or rawOut.AnySpecificMindOverMatter == true
            or rawOut.OnlySharedMindOverMatter == true
        ))
    local manaUnres = math.max(0, safe_num(
        m and m.manaUnreserved,
        safe_num(rawOut and rawOut.ManaUnreserved, safe_num(m and m.mana, 0))
    ))
    return math.max(1, life + es + (hasMoM and manaUnres or 0) + ward)
end

local function compute_effective_ehp_delta(baseOut, newOut, baseMetrics, newMetrics, worstPct)
    local rawBaseEhp = baseOut and baseOut.TotalEHP
    local rawNewEhp = newOut and newOut.TotalEHP
    local baseInf = is_infinite_ehp(rawBaseEhp, baseMetrics and baseMetrics.totalEhp)
    local newInf = is_infinite_ehp(rawNewEhp, newMetrics and newMetrics.totalEhp)

    if not baseInf and not newInf then
        local ehpDelta = round_n((newMetrics.totalEhp or 0) - (baseMetrics.totalEhp or 0), 1)
        local ehpPct = compute_pct_delta(baseMetrics.totalEhp, newMetrics.totalEhp)
        return ehpDelta, ehpPct, nil
    end

    local basePool = compute_defensive_pool(baseMetrics, baseOut)
    local newPool = compute_defensive_pool(newMetrics, newOut)
    local poolPct = compute_pct_delta(basePool, newPool)
    local ehpDelta = round_n(newPool - basePool, 1)
    local fallbackPct
    if (not baseInf) and newInf then
        -- Finite -> Infinite EHP (capped recovery / huge survival gain): NEVER negative!
        fallbackPct = round_n(math.max(poolPct, 15.0), 2)
    elseif baseInf and (not newInf) then
        -- Infinite -> Finite EHP (lost recovery immortality threshold): always penalize!
        fallbackPct = round_n(math.min(poolPct, -15.0), 2)
    else
        local finiteWorstPct = (baseMetrics.worstMaxHit < 1e8 and newMetrics.worstMaxHit < 1e8)
            and worstPct or poolPct
        fallbackPct = round_n((finiteWorstPct * 0.6) + (poolPct * 0.4), 2)
    end
    return ehpDelta, fallbackPct, fallbackPct
end

local function evaluate_item_in_slot(b, item, slotName, useFull, baseMetrics, bossBaseDps, bossIdx, unparsedCnt)
    local slotObj = b.itemsTab.slots[slotName]
    local curItem = slotObj and slotObj.selItemId and b.itemsTab.items[slotObj.selItemId]
    local isBuffItem = (item.type == "Flask" or item.type == "Charm")

    local effBaseOut = ARC_BRIDGE.state.calcBase
    local effBaseEnv = ARC_BRIDGE.state.mainEnv
    local effBaseMetrics = baseMetrics
    local newOut, swapEnv = nil, nil

    local slotWs = weapon_set_of_slot_name(slotName)
    local clearWs = get_skill_group_weapon_set(b, ARC_BRIDGE.state.clearSkillIndex or b.mainSocketGroup or 1)
    local crossWeaponSet = (slotWs ~= nil and slotWs ~= clearWs)
    local wsSkillIdx = crossWeaponSet and find_skill_for_weapon_set(b, slotWs, bossIdx) or nil

    -- P1-1: For Flasks & Charms, temporarily activate slotObj.active = true (restored unconditionally)
    -- so PoB2 computes real active-buff stats; also compute active baseline if curItem was inactive!
    -- P0-4: When useFull == true and mirroredSwapSlots is true for a Weapon 1/2 slot, mirror the swap
    -- slot temporarily inside pcall so Set II FullDPS skills see the candidate weapon too!
    local prevActive = slotObj and slotObj.active
    local tmpSwapSlot, prevSwapId, tmpOffSlot, prevOffId, tmpItemId = nil, nil, nil, nil, nil

    local okCalc, errCalc = pcall(function()
        if useFull and ARC_BRIDGE.state.mirroredSwapSlots == true
            and (slotName == "Weapon 1" or slotName == "Weapon 2" or slotName == "Weapon 1 Swap" or slotName == "Weapon 2 Swap")
        then
            local twinName
            if slotName == "Weapon 1" then twinName = "Weapon 1 Swap"
            elseif slotName == "Weapon 2" then twinName = "Weapon 2 Swap"
            elseif slotName == "Weapon 1 Swap" then twinName = "Weapon 1"
            elseif slotName == "Weapon 2 Swap" then twinName = "Weapon 2" end
            local twinSlot = twinName and b.itemsTab.slots[twinName]
            if slotObj and twinSlot and slotObj.selItemId == twinSlot.selItemId then
                prevSwapId = twinSlot.selItemId
                tmpSwapSlot = twinSlot
                tmpItemId = -999999
                b.itemsTab.items[tmpItemId] = item
                twinSlot.selItemId = tmpItemId
                if twinName:match("^Weapon 1") then
                    local twinOffUnequips = check_weapon1_offhand_compat(b, item, twinName, nil)
                    if twinOffUnequips then
                        local twinOffName = twinName:gsub("^Weapon 1", "Weapon 2")
                        local tOff = b.itemsTab.slots[twinOffName]
                        if tOff and tOff.selItemId and tOff.selItemId ~= 0 then
                            prevOffId = tOff.selItemId
                            tmpOffSlot = tOff
                            tOff.selItemId = 0
                        end
                    end
                end
            end
        end

        if crossWeaponSet then
            local wsBaseOv = { weaponSet = slotWs }
            if wsSkillIdx then wsBaseOv.mainSocketGroup = wsSkillIdx end
            local bOutWs, bEnvWs = run_calc_with_env(b, wsBaseOv, useFull, false)
            if bOutWs then
                effBaseOut = bOutWs
                effBaseEnv = bEnvWs or effBaseEnv
                effBaseMetrics = extract_output_metrics(bOutWs, bEnvWs or false)
            end
        end

        if isBuffItem and slotObj then
            slotObj.active = true
            if curItem and not prevActive then
                local bOutAct, bEnvAct = run_calc_with_env(b, {}, useFull, false)
                if bOutAct then
                    effBaseOut = bOutAct
                    effBaseEnv = bEnvAct or effBaseEnv
                    effBaseMetrics = extract_output_metrics(bOutAct, bEnvAct or false)
                end
            end
        end
        local swapOv = { repSlotName = slotName, repItem = item }
        if crossWeaponSet then
            swapOv.weaponSet = slotWs
            if wsSkillIdx then swapOv.mainSocketGroup = wsSkillIdx end
        end
        newOut, swapEnv = run_calc_with_env(b, swapOv, useFull, false)
    end)

    -- Unconditionally restore any temporary state
    if isBuffItem and slotObj then
        slotObj.active = prevActive
    end
    if tmpSwapSlot then
        tmpSwapSlot.selItemId = prevSwapId
    end
    if tmpOffSlot then
        tmpOffSlot.selItemId = prevOffId
    end
    if tmpItemId then
        b.itemsTab.items[tmpItemId] = nil
    end
    if not okCalc then
        error(errCalc)
    end

    local newMetrics = extract_output_metrics(newOut, swapEnv or false)

    -- v8.0: Boss evaluation respects Weapon Set I/II cleanly (including Weapon 1 Swap / Weapon 2 Swap!)
    local bossDelta, bossPct = nil, nil
    if bossBaseDps and bossIdx then
        local bossRepSlot, shouldEvalBoss, bossEvalWs = resolve_boss_rep_slot(b, slotName, bossIdx)
        if shouldEvalBoss and bossRepSlot then
            local bEval = nil
            local bossOv = { repSlotName = bossRepSlot, repItem = item }
            if bossEvalWs then bossOv.weaponSet = bossEvalWs end
            local okB = pcall(function()
                if isBuffItem and slotObj then slotObj.active = true end
                bEval = eval_boss_skill(b, bossOv)
            end)
            if isBuffItem and slotObj then slotObj.active = prevActive end
            if okB and bEval then
                local baseBossForDelta = bossBaseDps
                local origBossWs = get_skill_group_weapon_set(b, bossIdx)
                if bossEvalWs and bossEvalWs ~= origBossWs then
                    local okBW, bWsBase = pcall(function()
                        return eval_boss_skill(b, { weaponSet = bossEvalWs })
                    end)
                    if okBW and bWsBase and bWsBase.dps then
                        baseBossForDelta = bWsBase.dps
                    end
                elseif isBuffItem and curItem and not prevActive then
                    local okBA, bActBase = pcall(function()
                        slotObj.active = true
                        return eval_boss_skill(b, {})
                    end)
                    slotObj.active = prevActive
                    if okBA and bActBase and bActBase.dps then
                        baseBossForDelta = bActBase.dps
                    end
                end
                bossDelta = round_n(bEval.dps - baseBossForDelta, 1)
                bossPct = compute_pct_delta(baseBossForDelta, bEval.dps)
            end
        end
    end

    -- P0-3: Diff effective_primary_dps (FullDPS when useFull, else CombinedDPS / TotalDotDPS / AvgHit)
    local basePrimaryDps = effective_primary_dps(effBaseMetrics, useFull)
    local newPrimaryDps = effective_primary_dps(newMetrics, useFull)
    local dpsDelta = round_n(newPrimaryDps - basePrimaryDps, 1)
    local dpsPct = compute_pct_delta(basePrimaryDps, newPrimaryDps)

    local worstDelta = newMetrics.worstMaxHit - effBaseMetrics.worstMaxHit
    local worstPct = compute_pct_delta(effBaseMetrics.worstMaxHit, newMetrics.worstMaxHit)

    -- v8.0: Guard TotalEHP = math.huge with CI + EB + MoM + Ward defensive pool & finite<->infinite directionality!
    local ehpDelta, ehpPct, effEhpFallbackPct = compute_effective_ehp_delta(
        effBaseOut, newOut, effBaseMetrics, newMetrics, worstPct
    )

    local warnings, flags = collect_swap_warnings(
        b, item, slotName, effBaseOut, newOut, effBaseMetrics, newMetrics, swapEnv, unparsedCnt, basePrimaryDps, newPrimaryDps, effBaseEnv
    )

    local itemType = item.type or (item.base and item.base.type) or ""
    local moveSpeedDeltaPct = round_n((newMetrics.moveSpeedPct or 0) - (effBaseMetrics.moveSpeedPct or 0), 1)
    flags.isDefensiveOffhand = (itemType == "Shield" or itemType == "Buckler" or itemType == "Focus" or itemType == "Sceptre")
    flags.isBoots = (slotName == "Boots")
    flags.moveSpeedDeltaPct = moveSpeedDeltaPct
    flags.effEhpFallbackPct = effEhpFallbackPct

    local verdict, composite, tradeoffWarning = grade_delta(dpsPct, bossPct, ehpPct, worstPct, slotName, flags)
    if tradeoffWarning then
        warnings[#warnings + 1] = tradeoffWarning
    end

    -- P1-1: Flask & Charm active-buff / recovery-utility verdicts & notes
    if isBuffItem then
        table.insert(warnings, 1, "Active buff effect (while triggered/active)")
        if verdict ~= "BLOCKED" then
            local hasStatDelta = (math.abs(dpsPct) >= 0.1)
                or (math.abs(ehpPct) >= 0.1)
                or (math.abs(worstPct) >= 0.1)
                or (newMetrics.fireRes ~= effBaseMetrics.fireRes)
                or (newMetrics.coldRes ~= effBaseMetrics.coldRes)
                or (newMetrics.lightRes ~= effBaseMetrics.lightRes)
                or (newMetrics.chaosRes ~= effBaseMetrics.chaosRes)
            if hasStatDelta then
                if verdict ~= "DOWNGRADE" then
                    verdict = "ACTIVE_BUFF"
                end
            elseif item.type == "Flask" and item.flaskData then
                local newRec = safe_num(item.flaskData.lifeTotal, 0) + safe_num(item.flaskData.manaTotal, 0)
                local newUses = safe_num(item.flaskData.chargesMax, 0) / math.max(1, safe_num(item.flaskData.chargesUsed, 1))
                if curItem and curItem.flaskData then
                    local baseRec = safe_num(curItem.flaskData.lifeTotal, 0) + safe_num(curItem.flaskData.manaTotal, 0)
                    local baseUses = safe_num(curItem.flaskData.chargesMax, 0) / math.max(1, safe_num(curItem.flaskData.chargesUsed, 1))
                    local recPct = compute_pct_delta(baseRec, newRec)
                    warnings[#warnings + 1] = string.format(
                        "Recovery: %d → %d (%+.0f%%) · Uses: %.1f → %.1f",
                        math.floor(baseRec + 0.5), math.floor(newRec + 0.5), recPct, baseUses, newUses
                    )
                    if recPct <= -15.0 then
                        verdict = "DOWNGRADE"
                        composite = round_n(math.min(composite, recPct * 0.5), 2)
                    else
                        verdict = "UTILITY"
                        composite = round_n(math.max(composite, recPct * 0.5 + (newUses - baseUses) * 3.0), 2)
                    end
                else
                    warnings[#warnings + 1] = string.format(
                        "Recovery: %d · Uses: %.1f",
                        math.floor(newRec + 0.5), newUses
                    )
                    verdict = "UTILITY"
                end
            elseif item.type == "Charm" and item.charmData then
                local newDur = safe_num(item.charmData.duration, 0)
                local newUses = safe_num(item.charmData.chargesMax, 0) / math.max(1, safe_num(item.charmData.chargesUsed, 1))
                if curItem and curItem.charmData then
                    local baseDur = safe_num(curItem.charmData.duration, 0)
                    local baseUses = safe_num(curItem.charmData.chargesMax, 0) / math.max(1, safe_num(curItem.charmData.chargesUsed, 1))
                    warnings[#warnings + 1] = string.format(
                        "Duration: %.1fs → %.1fs · Uses: %.1f → %.1f",
                        baseDur, newDur, baseUses, newUses
                    )
                end
                verdict = "UTILITY"
            else
                verdict = "UTILITY"
            end
        end
    end

    local manaDelta = safe_i64((newMetrics.mana or 0) - (effBaseMetrics.mana or 0))
    local blockChanceDelta = round_n((newMetrics.blockChance or 0) - (effBaseMetrics.blockChance or 0), 1)
    local spiritUnreservedDelta = safe_i64(
        (newMetrics.spiritUnreservedStrict or newMetrics.spiritUnreserved or 0)
        - (effBaseMetrics.spiritUnreservedStrict or effBaseMetrics.spiritUnreserved or 0)
    )
    local manaSustainNetDelta = round_n(
        (newMetrics.manaSustainNet or newMetrics.manaNetPerSec or 0)
        - (effBaseMetrics.manaSustainNet or effBaseMetrics.manaNetPerSec or 0),
        1
    )

    return {
        slotName = slotName,
        equippedName = curItem and (curItem.name or curItem.title or curItem.baseName) or "(Empty)",
        verdict = verdict,
        compositeScore = composite,
        clearDpsDelta = dpsDelta,
        clearDpsPct = dpsPct,
        bossDpsDelta = bossDelta,
        bossDpsPct = bossPct,
        ehpDelta = ehpDelta,
        ehpPct = ehpPct,
        worstMaxHitDelta = worstDelta,
        worstMaxHitPct = worstPct,
        newWorstMaxHitType = newMetrics.worstMaxHitType,
        lifeDelta = newMetrics.life - effBaseMetrics.life,
        esDelta = newMetrics.energyShield - effBaseMetrics.energyShield,
        manaDelta = manaDelta,
        armourDelta = newMetrics.armour - effBaseMetrics.armour,
        evasionDelta = newMetrics.evasion - effBaseMetrics.evasion,
        evadeChanceDelta = round_n(newMetrics.evadeChance - effBaseMetrics.evadeChance, 1),
        deflectChanceDelta = round_n(newMetrics.deflectChance - effBaseMetrics.deflectChance, 1),
        blockChanceDelta = blockChanceDelta,
        fireResDelta = newMetrics.fireRes - effBaseMetrics.fireRes,
        coldResDelta = newMetrics.coldRes - effBaseMetrics.coldRes,
        lightResDelta = newMetrics.lightRes - effBaseMetrics.lightRes,
        chaosResDelta = newMetrics.chaosRes - effBaseMetrics.chaosRes,
        spiritDelta = newMetrics.spirit - effBaseMetrics.spirit,
        spiritUnreservedDelta = spiritUnreservedDelta,
        manaSustainNetDelta = manaSustainNetDelta,
        moveSpeedDeltaPct = moveSpeedDeltaPct,
        lifeLeechDelta = round_n(newMetrics.lifeLeechRate - effBaseMetrics.lifeLeechRate, 1),
        manaLeechDelta = round_n(newMetrics.manaLeechRate - effBaseMetrics.manaLeechRate, 1),
        strDelta = newMetrics.str - effBaseMetrics.str,
        dexDelta = newMetrics.dex - effBaseMetrics.dex,
        intDelta = newMetrics.intel - effBaseMetrics.intel,
        hasLevelBlocker = (flags.hasLevelBlocker == true),
        hasAttrBlocker = (flags.hasAttrBlocker == true),
        hasSpiritBlocker = (flags.hasSpiritBlocker == true),
        hasManaBlocker = (flags.hasManaBlocker == true),
        dropsMaxHit = (flags.dropsMaxHit == true),
        breaksResistCap = (flags.breaksResistCap == true),
        unequipsOffhand = (flags.unequipsOffhand == true),
        disablesMainSkill = (flags.disablesMainSkill == true),
        unparsedModCount = safe_u32(unparsedCnt or 0),
        isBuffItem = (isBuffItem == true),
        warnings = warnings,
        afterMetrics = newMetrics,
    }
end

local function is_better_slot_eval(cand, best)
    if not best then return true end
    local cBlocked = (cand.verdict == "BLOCKED")
    local bBlocked = (best.verdict == "BLOCKED")
    if cBlocked ~= bBlocked then return not cBlocked end
    local cScore = (cand.compositeScore or -1e9) - (cand.breaksResistCap == true and 12.0 or 0)
    local bScore = (best.compositeScore or -1e9) - (best.breaksResistCap == true and 12.0 or 0)
    return cScore > bScore
end

-- Exact PoE 2 Catalyst tables matching pob2-runtime/bundle/src/Classes/Item.lua:15-16
local FAIR_CATALYST_NAMES = {
    "Flesh", "Neural", "Carapace", "Uul-Netol's", "Xoph's", "Tul's",
    "Esh's", "Chayula's", "Reaver", "Sibilant", "Skittering", "Adaptive", "Necrotic",
}
local FAIR_CATALYST_DESCRIPTORS = {
    "Life", "Mana", "Defence", "Physical", "Fire", "Cold",
    "Lightning", "Chaos", "Attack", "Caster", "Speed", "Attribute", "Minion",
}

local function extract_item_anoint(it)
    if not it then return nil, nil end
    for _, list in ipairs({ it.enchantModLines, it.implicitModLines }) do
        if type(list) == "table" then
            for _, m in ipairs(list) do
                if type(m) == "table" and type(m.line) == "string" then
                    local clean = m.line:gsub("%b{}", ""):gsub("%s*%(enchant%)%s*$", ""):match("^%s*(.-)%s*$")
                    local notable = clean and clean:match("^Allocates%s+(.+)$")
                    if notable and notable ~= "" then
                        return notable, "Allocates " .. notable
                    end
                end
            end
        end
    end
    return nil, nil
end

local function extract_item_catalyst(it)
    if not it then return nil, nil, 0 end
    local catId = it.catalyst
    local catQ = safe_u32(it.catalystQuality or 0)
    if (not catId or catId <= 0 or catQ <= 0) and type(it.raw) == "string" then
        for ln in it.raw:gmatch("[^\r\n]+") do
            local desc, qStr = ln:match("^%s*Quality%s*%(([%a%s]-)%s*Modifiers%):%s*%+?(%d+)%%")
            if not desc then
                desc, qStr = ln:match("^%s*Quality%s*%(([%a%s]+)%):%s*%+?(%d+)%%")
            end
            if desc and qStr then
                local dClean = desc:match("^%s*(.-)%s*$"):lower()
                for i, dName in ipairs(FAIR_CATALYST_DESCRIPTORS) do
                    if dName:lower() == dClean then
                        catId = i
                        catQ = safe_u32(tonumber(qStr) or 0)
                        break
                    end
                end
            else
                local cNm = ln:match("^%s*Catalyst:%s*(.+)$")
                if cNm then
                    local cClean = cNm:match("^%s*(.-)%s*$"):lower()
                    for i, cn in ipairs(FAIR_CATALYST_NAMES) do
                        if cn:lower() == cClean then catId = i; break end
                    end
                end
                local cq = ln:match("^%s*CatalystQuality:%s*(%d+)")
                if cq then catQ = safe_u32(tonumber(cq) or 0) end
            end
        end
    end
    if catId and catId >= 1 and catId <= #FAIR_CATALYST_DESCRIPTORS and catQ > 0 then
        return catId, FAIR_CATALYST_DESCRIPTORS[catId], math.min(20, catQ)
    end
    return nil, nil, 0
end

local function normalize_mod_tag_key(line)
    if type(line) ~= "string" then return "" end
    return line:gsub("%b{}", ""):gsub("%(%-?%d+%.?%d*%-%-?%d+%.?%d*%)", "#"):gsub("%-?%d+%.?%d*", "#"):gsub("%s+", " "):lower():match("^%s*(.-)%s*$") or ""
end

local function populate_missing_mod_tags_for_catalyst(b, simItem)
    if not simItem then return end
    if not ARC_BRIDGE.state.modLineTagsCache and b and b.data and b.data.itemMods and b.data.itemMods.Item then
        local cache = {}
        for _, mDef in pairs(b.data.itemMods.Item) do
            if type(mDef) == "table" and type(mDef.modTags) == "table" and #mDef.modTags > 0 then
                for _, ln in ipairs(mDef) do
                    if type(ln) == "string" and ln ~= "" then
                        local k = normalize_mod_tag_key(ln)
                        if k ~= "" and not cache[k] then
                            cache[k] = mDef.modTags
                        end
                    end
                end
            end
        end
        ARC_BRIDGE.state.modLineTagsCache = cache
    end
    local cache = ARC_BRIDGE.state.modLineTagsCache or {}
    local function infer_fallback_tags(lo)
        local tags = {}
        if lo:find("life", 1, true) then tags[#tags + 1] = "life" end
        if lo:find("mana", 1, true) then tags[#tags + 1] = "mana" end
        if lo:find("armour", 1, true) or lo:find("evasion", 1, true) or lo:find("energy shield", 1, true) or lo:find("defences", 1, true) then
            tags[#tags + 1] = "defences"
        end
        if lo:find("physical", 1, true) then tags[#tags + 1] = "physical" end
        if lo:find("fire", 1, true) or lo:find("all elemental resistances", 1, true) then tags[#tags + 1] = "fire" end
        if lo:find("cold", 1, true) or lo:find("all elemental resistances", 1, true) then tags[#tags + 1] = "cold" end
        if lo:find("lightning", 1, true) or lo:find("all elemental resistances", 1, true) then tags[#tags + 1] = "lightning" end
        if lo:find("chaos", 1, true) then tags[#tags + 1] = "chaos" end
        if lo:find("to attacks", 1, true) or lo:find("attack ", 1, true) or lo:find("accuracy", 1, true) then tags[#tags + 1] = "attack" end
        if lo:find("spell", 1, true) or lo:find("cast ", 1, true) then tags[#tags + 1] = "caster" end
        if lo:find("speed", 1, true) then tags[#tags + 1] = "speed" end
        if lo:find("strength", 1, true) or lo:find("dexterity", 1, true) or lo:find("intelligence", 1, true) or lo:find("all attributes", 1, true) then
            tags[#tags + 1] = "attribute"
        end
        if lo:find("minion", 1, true) then tags[#tags + 1] = "minion" end
        return tags
    end
    for _, list in ipairs({ simItem.implicitModLines, simItem.explicitModLines }) do
        if type(list) == "table" then
            for _, m in ipairs(list) do
                if type(m) == "table" and (type(m.modTags) ~= "table" or #m.modTags == 0) and type(m.line) == "string" then
                    local k = normalize_mod_tag_key(m.line)
                    local found = cache[k]
                    if found then
                        local cp = {}
                        for _, t in ipairs(found) do cp[#cp + 1] = t end
                        m.modTags = cp
                    else
                        m.modTags = infer_fallback_tags(m.line:lower())
                    end
                end
            end
        end
    end
end

local function is_rune_socket_bound(b, item, runeName)
    if not runeName or runeName == "" or runeName == "None" then return false end
    local rd = b and b.data and b.data.itemMods and b.data.itemMods.Runes and b.data.itemMods.Runes[runeName]
    if type(rd) ~= "table" then return false end
    local okT, bt, st = pcall(function() return item:GetSocketedAugmentTypes() end)
    if okT then
        if st and type(rd[st]) == "table" and rd[st].isSocketBound then return true end
        if bt and type(rd[bt]) == "table" and rd[bt].isSocketBound then return true end
    end
    for _, v in pairs(rd) do
        if type(v) == "table" and v.isSocketBound then return true end
    end
    return false
end

local function runes_multiset_equal(a, c)
    if #a ~= #c then return false end
    local counts = {}
    for _, v in ipairs(a) do counts[v] = (counts[v] or 0) + 1 end
    for _, v in ipairs(c) do
        local cur = counts[v]
        if not cur or cur <= 0 then return false end
        counts[v] = cur - 1
    end
    return true
end

local function build_fair_blocker_context(b, simItem, slotName, effBaseOut, effBaseMetrics, effBaseEnv)
    local modDB = (effBaseEnv and effBaseEnv.player and effBaseEnv.player.modDB)
        or (b.calcsTab and b.calcsTab.mainEnv and b.calcsTab.mainEnv.player and b.calcsTab.mainEnv.player.modDB)
    local isWep = simItem.base and (simItem.base.weapon ~= nil)
    local candIsMelee = isWep and b.data and b.data.weaponTypeInfo
        and b.data.weaponTypeInfo[simItem.base.type]
        and b.data.weaponTypeInfo[simItem.base.type].melee == true
    local isCI = (effBaseOut and effBaseOut.ChaosInoculation == true)
        or ((effBaseMetrics.life or 0) == 1 and (effBaseMetrics.chaosRes or 0) >= 100)
    return {
        baseSlot = (slotName or ""):gsub(" Swap$", ""):gsub(" Set 3$", ""),
        isWep = isWep,
        candIsMelee = candIsMelee,
        isCI = isCI,
        ignoreAttrReq = modDB and modDB:Flag(nil, "IgnoreAttributeRequirements") or false,
        gemHighestAttr = modDB and modDB:Flag(nil, "GemAttributeRequirementsSatisfiedByHighestAttribute") or false,
        strSatisfiesMelee = modDB and modDB:Flag(nil, "StrengthSatisfiesMeleeWeaponsAndSkills") or false,
        candRawStr = safe_u32(simItem.requirements and (simItem.requirements.strMod or simItem.requirements.str)),
        candRawDex = safe_u32(simItem.requirements and (simItem.requirements.dexMod or simItem.requirements.dex)),
        candRawInt = safe_u32(simItem.requirements and (simItem.requirements.intMod or simItem.requirements.int)),
        baseMetrics = effBaseMetrics,
    }
end

local function score_fair_rune_blockers(ctx, nm, out)
    local bm = ctx.baseMetrics
    local penalty = 0.0

    -- 1. Resist cap break priority (huge bonus for fixing broken Fire/Cold/Light/Chaos caps!)
    local resBroken = false
    local resDeficit = 0
    local checks = {
        { b = bm.fireRes, n = nm.fireRes, bCap = bm.fireResMax, nCap = nm.fireResMax, below = true },
        { b = bm.coldRes, n = nm.coldRes, bCap = bm.coldResMax, nCap = nm.coldResMax, below = true },
        { b = bm.lightRes, n = nm.lightRes, bCap = bm.lightResMax, nCap = nm.lightResMax, below = true },
    }
    if not ctx.isCI then
        checks[4] = { b = bm.chaosRes, n = nm.chaosRes, bCap = bm.chaosResMax, nCap = nm.chaosResMax, below = false }
    end
    for _, rc in ipairs(checks) do
        if rc.b >= rc.bCap and rc.n < rc.nCap then
            resBroken = true
            resDeficit = resDeficit + (rc.nCap - rc.n)
        elseif rc.below and rc.b < rc.bCap and (rc.n - rc.b) <= -10 then
            resBroken = true
            resDeficit = resDeficit + math.max(0, rc.b - rc.n)
        end
    end
    if resBroken then
        penalty = penalty - 45.0 - (resDeficit * 1.5)
    end

    -- 2. Attribute blocker priority (huge bonus for fixing Str/Dex/Int shortfall!)
    if not ctx.ignoreAttrReq then
        local mult = safe_num(
            ctx.isWep and (out and out.GlobalWeaponAttributeRequirements)
                or (out and out.GlobalItemAttributeRequirements),
            1.0
        )
        local highNew = math.max(nm.str or 0, nm.dex or 0, nm.intel or 0)
        local highBase = math.max(bm.str or 0, bm.dex or 0, bm.intel or 0)
        local attrDeficit = 0
        local aList = {
            { k = "Str", have = nm.str or 0, req = nm.reqStr or 0, bHave = bm.str or 0, bReq = bm.reqStr or 0, cRaw = ctx.candRawStr },
            { k = "Dex", have = nm.dex or 0, req = nm.reqDex or 0, bHave = bm.dex or 0, bReq = bm.reqDex or 0, cRaw = ctx.candRawDex },
            { k = "Int", have = nm.intel or 0, req = nm.reqInt or 0, bHave = bm.intel or 0, bReq = bm.reqInt or 0, cRaw = ctx.candRawInt },
        }
        for _, ac in ipairs(aList) do
            local cReq = opt_num(out and out[ac.k .. "RequirementsOn" .. ctx.baseSlot]) or math.floor(ac.cRaw * mult)
            local cHave = ac.have
            if ctx.strSatisfiesMelee and ctx.candIsMelee and ac.k ~= "Str" then
                cHave = math.max(cHave, nm.str or 0)
            end
            local d1 = math.max(0, cReq - cHave)
            local effHave, effBaseHave = ac.have, ac.bHave
            local srcObj = out and out["Req" .. ac.k .. "Item"]
            if ctx.gemHighestAttr and srcObj and (srcObj.source == "Gem" or srcObj.source == "Support Gems") then
                effHave, effBaseHave = highNew, highBase
            end
            local d2 = 0
            if ac.req > effHave then
                local def = ac.req - effHave
                local bDef = math.max(0, ac.bReq - effBaseHave)
                if def > bDef or ac.bReq <= effBaseHave then
                    d2 = def
                end
            end
            attrDeficit = attrDeficit + math.max(d1, d2)
        end
        if attrDeficit > 0 then
            penalty = penalty - 80.0 - (attrDeficit * 2.5)
        end
    end

    -- 3. Spirit blocker priority (huge bonus for clearing Spirit shortfall!)
    local sStrictN = nm.spiritUnreservedStrict or 0
    local sStrictB = bm.spiritUnreservedStrict or 0
    local sUnresN = nm.spiritUnreserved or 0
    local sUnresB = bm.spiritUnreserved or 0
    local spiritBlocked = (sStrictN < 0 and sStrictN < sStrictB)
        or (sUnresN < 0 and sUnresN < sUnresB)
        or ((nm.spirit or 0) < (bm.spirit or 0) and (sStrictN < 0 or sUnresN < 0))
    if spiritBlocked then
        local sDef = math.max(0, -math.min(sStrictN, sUnresN))
        penalty = penalty - 90.0 - (sDef * 3.0)
    end

    return penalty
end

local function pick_optimal_fair_runes(b, simItem, slotName, targetSockets, lockedRunes, applicable, useFull, effBaseOut, effBaseMetrics, effBaseEnv, wsBaseOv, bossBaseDps, bossIdx, mode)
    local wDps, wEhp, wMax = mode_weights_lua(mode)
    local baseDpsVal = effective_primary_dps(effBaseMetrics, useFull)
    local blockerCtx = build_fair_blocker_context(b, simItem, slotName, effBaseOut, effBaseMetrics, effBaseEnv)

    local bossRepSlot, shouldEvalBoss, bossEvalWs = nil, false, nil
    local baseBossVal = bossBaseDps
    if bossBaseDps and bossIdx then
        bossRepSlot, shouldEvalBoss, bossEvalWs = resolve_boss_rep_slot(b, slotName, bossIdx)
        local origBossWs = get_skill_group_weapon_set(b, bossIdx)
        if shouldEvalBoss and bossEvalWs and bossEvalWs ~= origBossWs then
            local okBW, bWsBase = pcall(function()
                return eval_boss_skill(b, { weaponSet = bossEvalWs })
            end)
            if okBW and bWsBase and bWsBase.dps then
                baseBossVal = bWsBase.dps
            end
        end
    end

    simItem.itemSocketCount = targetSockets
    local usedLimitCounts = collect_equipped_augment_limits(b, slotName)
    local curRunes = {}
    for i = 1, targetSockets do
        if i <= #lockedRunes then
            curRunes[i] = lockedRunes[i]
            local lkey = rune_limit_key(b, simItem, lockedRunes[i])
            usedLimitCounts[lkey] = (usedLimitCounts[lkey] or 0) + 1
        else
            curRunes[i] = "None"
        end
    end

    local addedRunes = {}
    local maxAddedRuneLvl = 0
    local slotsToFill = targetSockets - #lockedRunes
    local candidatePool = applicable

    for fillStep = 1, slotsToFill do
        local idx = #lockedRunes + fillStep
        local scored = {}
        for _, r in ipairs(candidatePool) do
            if r.limit <= 0 or (usedLimitCounts[r.limitKey] or 0) < r.limit then
                curRunes[idx] = r.name
                simItem.runes = curRunes
                local okU = pcall(function()
                    simItem:UpdateRunes()
                    simItem:BuildModList()
                end)
                if okU then
                    local calcOv = { repSlotName = slotName, repItem = simItem }
                    if wsBaseOv then
                        calcOv.weaponSet = wsBaseOv.weaponSet
                        calcOv.mainSocketGroup = wsBaseOv.mainSocketGroup
                    end
                    local okC, out = pcall(function()
                        return ARC_BRIDGE.state.calcFunc(calcOv, useFull)
                    end)
                    if okC and out then
                        -- Pass effBaseEnv (NOT false!) so minion builds NEVER flip actors between raw & fair!
                        local nm = extract_output_metrics(out, effBaseEnv)
                        local dPct = compute_pct_delta(baseDpsVal, effective_primary_dps(nm, useFull))
                        local wPct = compute_pct_delta(effBaseMetrics.worstMaxHit, nm.worstMaxHit)
                        local _, ePct = compute_effective_ehp_delta(effBaseOut, out, effBaseMetrics, nm, wPct)
                        local blockerPen = score_fair_rune_blockers(blockerCtx, nm, out)
                        local sc = (dPct * wDps) + (ePct * wEhp) + (wPct * wMax) + blockerPen
                        scored[#scored + 1] = {
                            rune = r,
                            score = sc,
                            dPct = dPct,
                            ePct = ePct,
                            wPct = wPct,
                            blockerPen = blockerPen,
                        }
                    end
                end
            end
        end
        table.sort(scored, function(a, b2) return a.score > b2.score end)

        -- Stage 2: Boss-DPS-aware tie-break on top <= 5 finalists (fast <5ms!)
        if shouldEvalBoss and bossRepSlot and baseBossVal and #scored > 1 then
            local topN = math.min(#scored, 5)
            for k = 1, topN do
                local entry = scored[k]
                curRunes[idx] = entry.rune.name
                simItem.runes = curRunes
                local okU2 = pcall(function()
                    simItem:UpdateRunes()
                    simItem:BuildModList()
                end)
                if okU2 then
                    local bossOv = { repSlotName = bossRepSlot, repItem = simItem }
                    if bossEvalWs then bossOv.weaponSet = bossEvalWs end
                    local okB, bEval = pcall(eval_boss_skill, b, bossOv)
                    if okB and bEval and bEval.dps then
                        local bPct = compute_pct_delta(baseBossVal, bEval.dps)
                        local effDps = (entry.dPct * 0.65) + (bPct * 0.35)
                        entry.score = (effDps * wDps) + (entry.ePct * wEhp) + (entry.wPct * wMax) + entry.blockerPen
                    end
                end
            end
            table.sort(scored, function(a, b2) return a.score > b2.score end)
        end

        local best = scored[1]
        if best then
            curRunes[idx] = best.rune.name
            usedLimitCounts[best.rune.limitKey] = (usedLimitCounts[best.rune.limitKey] or 0) + 1
            addedRunes[#addedRunes + 1] = best.rune.name
            if (best.rune.levelReq or 0) > maxAddedRuneLvl then
                maxAddedRuneLvl = best.rune.levelReq
            end
            if fillStep == 1 and #scored > 6 then
                candidatePool = {}
                local addedSet = {}
                for k = 1, 6 do
                    candidatePool[#candidatePool + 1] = scored[k].rune
                    addedSet[scored[k].rune.name] = true
                end
                local extraUnlimited = 0
                for k = 7, #scored do
                    local cand = scored[k].rune
                    if (cand.limit or 0) <= 0 and not addedSet[cand.name] then
                        candidatePool[#candidatePool + 1] = cand
                        addedSet[cand.name] = true
                        extraUnlimited = extraUnlimited + 1
                        if extraUnlimited >= 3 then break end
                    end
                end
            end
        else
            curRunes[idx] = "None"
        end
    end

    simItem.runes = curRunes
    simItem:UpdateRunes()
    return curRunes, addedRunes, maxAddedRuneLvl
end

local function simulate_fair_sockets(b, rawText, candItem, slotName, useFull, baseMetrics, bossBaseMetrics, bossIdx, mode, unparsedCnt, rawEval)
    -- Gate #3 M3: Mirrored items can NEVER be socketed, Artificer'd, Anointed, Catalyzed, or Quality-upgraded!
    if candItem.mirrored then return nil end

    local slotObj = b.itemsTab.slots[slotName]
    local eqItem = slotObj and slotObj.selItemId and b.itemsTab.items[slotObj.selItemId]
    local eqSockets = eqItem and safe_u32(eqItem.itemSocketCount) or 0
    local eqQuality = eqItem and safe_u32(eqItem.quality) or 0
    local isModifiable = (not candItem.corrupted and not candItem.sanctified)

    -- 1. Amulet Anoint parity: copy equipped Allocates <Notable> onto unanointed non-corrupted candidate Amulet!
    local copiedAnoint, anointLine = nil, nil
    if isModifiable and eqItem and (candItem.type == "Amulet" or slotName == "Amulet") then
        if not extract_item_anoint(candItem) then
            local eqA, eqALine = extract_item_anoint(eqItem)
            if eqA then
                copiedAnoint = eqA
                anointLine = eqALine
            end
        end
    end

    -- 2. Jewellery Catalyst parity: copy equipped Quality (<Type> Modifiers): +X% onto Ring/Amulet/Belt!
    local copiedCatalystId, copiedCatalyst, targetCatQuality = nil, nil, 0
    local isJewellery = (candItem.type == "Ring" or candItem.type == "Amulet" or candItem.type == "Belt")
    if isModifiable and isJewellery and eqItem then
        local candCatId, _, candCatQ = extract_item_catalyst(candItem)
        if not candCatId or candCatQ <= 0 then
            local eqCatId, eqCatDesc, eqCatQ = extract_item_catalyst(eqItem)
            if eqCatId and eqCatDesc and eqCatQ > 0 then
                copiedCatalystId = eqCatId
                copiedCatalyst = eqCatDesc
                targetCatQuality = math.min(20, eqCatQ)
            end
        end
    end

    -- 3. Quality parity: Weapons, Armour, AND PoE 2 Caster Weapons (Wand / Staff / Sceptre)!
    local candQuality = safe_u32(candItem.quality)
    local candBaseType = (candItem.base and candItem.base.type) or candItem.type or ""
    local isCasterWep = (candBaseType == "Wand" or candBaseType == "Staff" or candBaseType == "Sceptre")
        or (candItem.base and candItem.base.tags and (
            candItem.base.tags.wand == true
            or candItem.base.tags.staff == true
            or candItem.base.tags.sceptre == true
        ))
    local isQualifiable = candItem.base and (candItem.base.weapon ~= nil or candItem.base.armour ~= nil or isCasterWep)
    local targetQuality = candQuality
    if isQualifiable and isModifiable and eqQuality > candQuality then
        targetQuality = math.min(20, eqQuality)
    end
    local addedQuality = math.max(0, targetQuality - candQuality)

    -- 4. Socket parity & Replaceable non-socket-bound pre-socketed runes!
    local maxNat = max_natural_sockets(b, candItem)
    local candSockets = safe_u32(candItem.itemSocketCount)
    local candRunes, lockedRunes = {}, {}
    local replaceableCount = 0
    for i = 1, candSockets do
        local rn = candItem.runes and candItem.runes[i]
        if type(rn) == "string" and rn ~= "" and rn ~= "None" then
            candRunes[#candRunes + 1] = rn
            if (not isModifiable) or is_rune_socket_bound(b, candItem, rn) then
                lockedRunes[#lockedRunes + 1] = rn
            else
                replaceableCount = replaceableCount + 1
            end
        end
    end
    local candFilled = #candRunes
    local hasUninferredRuneLines = (candFilled == 0 and #(candItem.runeModLines or {}) > 0)

    local targetSockets = candSockets
    if maxNat > 0 and isModifiable then
        if eqSockets > 0 then
            targetSockets = math.max(candSockets, math.min(maxNat, eqSockets))
        else
            targetSockets = candSockets
        end
    end
    local canReplacePreSocketed = isModifiable and (replaceableCount > 0 or hasUninferredRuneLines)
    local canSimSockets
    if isModifiable then
        canSimSockets = (maxNat > 0) and (targetSockets > #lockedRunes) and ((targetSockets > candFilled) or canReplacePreSocketed)
    else
        -- Corrupted/Sanctified: only fill already-empty sockets, never wipe uninferred rune lines!
        canSimSockets = (maxNat > 0) and (targetSockets > candFilled) and (not hasUninferredRuneLines)
    end

    if not canSimSockets and addedQuality <= 0 and not copiedAnoint and not copiedCatalyst then
        return nil
    end

    -- Clone freshly so original item is never mutated!
    local okClone, simItem = pcall(function() return new("Item"):Item(rawText) end)
    if not okClone or not simItem or not simItem.base then return nil end

    local needsReparse = false
    if addedQuality > 0 then
        simItem.quality = targetQuality
    end
    if copiedAnoint and anointLine then
        simItem.enchantModLines = simItem.enchantModLines or {}
        simItem.enchantModLines[#simItem.enchantModLines + 1] = { line = anointLine, enchant = true }
        needsReparse = true
    end
    if copiedCatalystId and targetCatQuality > 0 then
        populate_missing_mod_tags_for_catalyst(b, simItem)
        simItem.catalyst = copiedCatalystId
        simItem.catalystQuality = targetCatQuality
        needsReparse = true
    end
    if canSimSockets and canReplacePreSocketed then
        -- Strip non-socket-bound pre-socketed runes / uninferred {rune} lines cleanly before testing optimal runes!
        simItem.runes = {}
        for i = 1, #lockedRunes do simItem.runes[i] = lockedRunes[i] end
        simItem.runeModLines = {}
        simItem.itemSocketCount = targetSockets
        needsReparse = true
    end
    if needsReparse then
        local okRep = pcall(function() simItem:BuildAndParseRaw() end)
        if not okRep or not simItem.base then return nil end
        if addedQuality > 0 then simItem.quality = targetQuality end
        if canSimSockets then simItem.itemSocketCount = targetSockets end
    end

    local addedRunes = {}
    local curRunes = {}
    local finalSockets = candSockets
    local maxAddedRuneLvl = 0

    if canSimSockets then
        local eqUsesSoulCore = item_uses_soul_core(b, eqItem)
        local applicable = list_applicable_runes(b, candItem, safe_u32(b.characterLevel or 1), true, eqUsesSoulCore)
        if #applicable > 0 then
            finalSockets = targetSockets
            local effBaseOut = ARC_BRIDGE.state.calcBase
            local effBaseEnv = ARC_BRIDGE.state.mainEnv
            local effBaseMetrics = baseMetrics
            local wsBaseOv = nil
            local slotWs = weapon_set_of_slot_name(slotName)
            local clearWs = get_skill_group_weapon_set(b, ARC_BRIDGE.state.clearSkillIndex or b.mainSocketGroup or 1)
            if slotWs ~= nil and slotWs ~= clearWs then
                local wsSkillIdx = find_skill_for_weapon_set(b, slotWs, bossIdx)
                wsBaseOv = { weaponSet = slotWs, mainSocketGroup = wsSkillIdx }
                local bOutWs, bEnvWs = run_calc_with_env(b, wsBaseOv, useFull, false)
                if bOutWs then
                    effBaseOut = bOutWs
                    effBaseEnv = bEnvWs or effBaseEnv
                    effBaseMetrics = extract_output_metrics(bOutWs, bEnvWs or false)
                end
            end

            curRunes, addedRunes, maxAddedRuneLvl = pick_optimal_fair_runes(
                b, simItem, slotName, targetSockets, lockedRunes, applicable, useFull,
                effBaseOut, effBaseMetrics, effBaseEnv, wsBaseOv, bossBaseMetrics, bossIdx, mode
            )
        end
    end

    local onlyReplacedSameSocketCount = (not copiedAnoint and not copiedCatalyst and addedQuality <= 0
        and canReplacePreSocketed and finalSockets == candSockets and candFilled == candSockets)
    if #addedRunes == 0 and addedQuality <= 0 and not copiedAnoint and not copiedCatalyst then
        return nil
    end
    if onlyReplacedSameSocketCount and runes_multiset_equal(curRunes, candRunes) then
        return nil
    end

    simItem:BuildModList()
    if maxAddedRuneLvl > 0 then
        simItem.requirements = simItem.requirements or {}
        simItem.requirements.level = math.max(safe_u32(simItem.requirements.level), maxAddedRuneLvl)
    end

    local delta = evaluate_item_in_slot(b, simItem, slotName, useFull, baseMetrics, bossBaseMetrics, bossIdx, unparsedCnt)
    if onlyReplacedSameSocketCount and rawEval then
        local clearedBlocker = ((rawEval.verdict == "BLOCKED") and (delta.verdict ~= "BLOCKED"))
            or ((rawEval.breaksResistCap == true) and (delta.breaksResistCap ~= true))
        local improvedScore = (delta.compositeScore or -1e9) > ((rawEval.compositeScore or -1e9) + 0.05)
        local improvedDps = (delta.clearDpsPct or 0) > ((rawEval.clearDpsPct or 0) + 0.1)
        local improvedEhp = (delta.ehpPct or 0) > ((rawEval.ehpPct or 0) + 0.1)
        if not (clearedBlocker or improvedScore or improvedDps or improvedEhp) then
            return nil
        end
    end

    if copiedCatalyst then
        table.insert(delta.warnings, 1, "Fair: +" .. tostring(targetCatQuality) .. "% Catalyst (" .. copiedCatalyst .. ")")
    end
    if copiedAnoint then
        table.insert(delta.warnings, 1, "Fair: +Anoint (" .. copiedAnoint .. ")")
    end

    return {
        slotName = slotName,
        simulatedSockets = finalSockets,
        addedRunes = addedRunes,
        simulatedQuality = targetQuality,
        addedQuality = addedQuality,
        copiedAnoint = copiedAnoint,
        copiedCatalyst = copiedCatalyst,
        simulatedCatalystQuality = (copiedCatalyst ~= nil) and targetCatQuality or 0,
        replacedPreSocketed = (canReplacePreSocketed and #addedRunes > 0) or false,
        delta = delta,
    }
end

local function has_unidentified_line(rawText)
    if type(rawText) ~= "string" then return false end
    for ln in rawText:gmatch("[^\r\n]+") do
        if ln:match("^%s*(.-)%s*$") == "Unidentified" then
            return true
        end
    end
    return false
end

local function make_unidentified_compare_result(b, rawText, reqSlot, t0)
    local baseMetrics = extract_output_metrics(ARC_BRIDGE.state.calcBase)
    local ok, item = pcall(function() return new("Item"):Item(rawText) end)
    local parsedInfo = (ok and item and item.base) and extract_parsed_item_info(item) or nil
    local targetSlot = reqSlot
    if not targetSlot and ok and item and item.base then
        local cSlots = get_valid_candidate_slots(b, item, nil)
        targetSlot = cSlots[1] or (item.GetPrimarySlot and item:GetPrimarySlot()) or ""
    end
    targetSlot = targetSlot or ""
    local slotObj = targetSlot ~= "" and b.itemsTab and b.itemsTab.slots and b.itemsTab.slots[targetSlot]
    local curItem = slotObj and slotObj.selItemId and b.itemsTab.items[slotObj.selItemId]
    local warnMsg = "Item is Unidentified — identify it first for accurate PoB2 stats"
    local unidDelta = {
        slotName = targetSlot,
        equippedName = curItem and (curItem.name or curItem.title or curItem.baseName) or "(Empty)",
        verdict = "UNIDENTIFIED",
        compositeScore = 0,
        clearDpsDelta = 0,
        clearDpsPct = 0,
        bossDpsDelta = nil,
        bossDpsPct = nil,
        ehpDelta = 0,
        ehpPct = 0,
        worstMaxHitDelta = 0,
        worstMaxHitPct = 0,
        newWorstMaxHitType = baseMetrics.worstMaxHitType,
        lifeDelta = 0,
        esDelta = 0,
        manaDelta = 0,
        armourDelta = 0,
        evasionDelta = 0,
        evadeChanceDelta = 0,
        deflectChanceDelta = 0,
        blockChanceDelta = 0,
        fireResDelta = 0,
        coldResDelta = 0,
        lightResDelta = 0,
        chaosResDelta = 0,
        spiritDelta = 0,
        spiritUnreservedDelta = 0,
        manaSustainNetDelta = 0,
        moveSpeedDeltaPct = 0,
        lifeLeechDelta = 0,
        manaLeechDelta = 0,
        strDelta = 0,
        dexDelta = 0,
        intDelta = 0,
        hasLevelBlocker = false,
        hasAttrBlocker = false,
        hasSpiritBlocker = false,
        hasManaBlocker = false,
        dropsMaxHit = false,
        breaksResistCap = false,
        unequipsOffhand = false,
        disablesMainSkill = false,
        unparsedModCount = 0,
        isBuffItem = false,
        warnings = { warnMsg },
        afterMetrics = baseMetrics,
    }
    return {
        parsedItem = parsedInfo,
        verdict = "UNIDENTIFIED",
        warnings = { warnMsg },
        bestSlot = targetSlot,
        best = unidDelta,
        fairCompare = nil,
        fairCompareBySlot = nil,
        allSlots = { unidDelta },
        baseMetrics = baseMetrics,
        calcMs = safe_u32(GetTime() - t0),
    }
end

-- Normalize Trade-site / PoE-1 multi-line "Requirements:\nLevel: N\nStr: X\nDex: Y" blocks
-- into PoE 2's native "Requires: Level N, X Str, Y Dex" line so PoB2 Item.lua parses exact
-- level & attribute requirements without treating "Str: 53" / "Dex: 53" as unparsed mod lines.
local function normalize_requirements_block(rawText)
    if type(rawText) ~= "string" or not rawText:find("Requirements:", 1, true) then
        return rawText
    end
    local lines = {}
    for line in (rawText .. "\n"):gmatch("([^\r\n]*)\r?\n") do
        lines[#lines + 1] = line
    end
    if #lines > 0 and lines[#lines] == "" then
        lines[#lines] = nil
    end
    local out = {}
    local i = 1
    while i <= #lines do
        local trimmed = lines[i]:match("^%s*(.-)%s*$") or ""
        if trimmed == "Requirements:" then
            local reqLvl = nil
            local reqParts = {}
            local otherLines = {}
            local j = i + 1
            while j <= #lines do
                local t = lines[j]:match("^%s*(.-)%s*$") or ""
                if t == "--------" then break end
                local lv = t:match("^Level:%s*(%d+)")
                local st = t:match("^Str:%s*(%d+)")
                local dx = t:match("^Dex:%s*(%d+)")
                local it = t:match("^Int:%s*(%d+)")
                if lv then
                    reqLvl = lv
                elseif st then
                    reqParts[#reqParts + 1] = st .. " Str"
                elseif dx then
                    reqParts[#reqParts + 1] = dx .. " Dex"
                elseif it then
                    reqParts[#reqParts + 1] = it .. " Int"
                elseif t ~= "" then
                    otherLines[#otherLines + 1] = lines[j]
                end
                j = j + 1
            end
            if reqLvl or #reqParts > 0 then
                local joined = {}
                if reqLvl then joined[#joined + 1] = "Level " .. reqLvl end
                for _, p in ipairs(reqParts) do joined[#joined + 1] = p end
                out[#out + 1] = "Requires: " .. table.concat(joined, ", ")
                for _, ol in ipairs(otherLines) do out[#out + 1] = ol end
                i = j
            else
                out[#out + 1] = lines[i]
                i = i + 1
            end
        else
            out[#out + 1] = lines[i]
            i = i + 1
        end
    end
    return table.concat(out, "\n")
end

function ARC_BRIDGE.compare_item(req)
    local t0 = GetTime()
    req = type(req) == "table" and req or {}
    local b = __mainObject__.main.modes["BUILD"]
    if not ARC_BRIDGE.state.calcFunc or not ARC_BRIDGE.state.calcBase then
        refresh_warm_calculators()
    end

    local rawText = normalize_requirements_block(opt_str(req.rawText) or "")
    if rawText == "" then
        return { error = "Empty item text" }
    end

    local reqSlot = normalize_slot_name(req.slotName)
    if has_unidentified_line(rawText) then
        return make_unidentified_compare_result(b, rawText, reqSlot, t0)
    end

    local ok, item = pcall(function() return new("Item"):Item(rawText) end)
    if not ok or not item or not item.base then
        return { error = "PoB2 Item parser could not parse item text" }
    end

    local parsedInfo = extract_parsed_item_info(item)
    local candidateSlots = get_valid_candidate_slots(b, item, reqSlot)
    if #candidateSlots == 0 then
        local reason = reqSlot
            and ("Item '" .. (item.baseName or item.type or "?") .. "' cannot be equipped in slot '" .. reqSlot .. "' with current weapon setup")
            or ("Item '" .. (item.baseName or item.type or "?") .. "' cannot be equipped in any active slot with current weapon setup")
        return {
            parsedItem = parsedInfo,
            error = reason,
            calcMs = safe_u32(GetTime() - t0),
        }
    end

    local useFull = has_multi_full_dps(b)
    local baseMetrics = extract_output_metrics(ARC_BRIDGE.state.calcBase)
    local bossBaseDps = ARC_BRIDGE.state.bossBaseEval and ARC_BRIDGE.state.bossBaseEval.dps or nil
    local bossIdx = ARC_BRIDGE.state.bossSkillIndex

    local evaluations = {}
    local bestEval = nil

    for _, slotName in ipairs(candidateSlots) do
        local evalEntry = evaluate_item_in_slot(
            b, item, slotName, useFull, baseMetrics, bossBaseDps, bossIdx, parsedInfo.unparsedModCount
        )
        evaluations[#evaluations + 1] = evalEntry
        if is_better_slot_eval(evalEntry, bestEval) then
            bestEval = evalEntry
        end
    end

    local fairCompare = nil
    local fairCompareBySlot = nil
    if req.simulateFairSockets == true and bestEval then
        local rankedEvals = {}
        for _, ev in ipairs(evaluations) do rankedEvals[#rankedEvals + 1] = ev end
        table.sort(rankedEvals, is_better_slot_eval)
        local maxFairSlots = math.min(#rankedEvals, 2)
        for k = 1, maxFairSlots do
            local ev = rankedEvals[k]
            local okF, fc = pcall(
                simulate_fair_sockets, b, rawText, item, ev.slotName, useFull,
                baseMetrics, bossBaseDps, bossIdx, nil, parsedInfo.unparsedModCount, ev
            )
            if okF and fc then
                fairCompareBySlot = fairCompareBySlot or {}
                fairCompareBySlot[ev.slotName] = fc
                if ev.slotName == bestEval.slotName then
                    fairCompare = fc
                end
            end
        end
    end

    ARC_BRIDGE.state.totalCalcs = ARC_BRIDGE.state.totalCalcs + 1
    if ARC_BRIDGE.state.totalCalcs % 20 == 0 then
        collectgarbage("step", 200)
    end

    return {
        parsedItem = parsedInfo,
        bestSlot = bestEval and bestEval.slotName or candidateSlots[1],
        best = bestEval,
        fairCompare = fairCompare,
        fairCompareBySlot = fairCompareBySlot,
        allSlots = evaluations,
        baseMetrics = baseMetrics,
        calcMs = safe_u32(GetTime() - t0),
    }
end

local function compute_mode_gain_pct(delta, mode)
    if not delta then return -100.0 end
    local dpsPct = safe_num(delta.clearDpsPct, 0)
    local bossPct = delta.bossDpsPct ~= nil and safe_num(delta.bossDpsPct, dpsPct) or nil
    local effDps = bossPct and ((dpsPct * 0.65) + (bossPct * 0.35)) or dpsPct
    local ehpPct = safe_num(delta.ehpPct, 0)
    local worstPct = safe_num(delta.worstMaxHitPct, 0)
    local m = (opt_str(mode) or "balanced"):lower()
    if m == "dps" or m == "max_dps" then
        return round_n(effDps, 2)
    elseif m == "survival" or m == "ehp" then
        return round_n((ehpPct * 0.60) + (worstPct * 0.40), 2)
    end
    -- Convex balanced blend (weights sum to 1.00; zero ilvl bias)
    return round_n((effDps * 0.60) + (ehpPct * 0.25) + (worstPct * 0.15), 2)
end

-- Pass 3 (v5.2): Batch-evaluates up to 10 candidate items in a single warm PoB2 pass (~100-200ms total).
function ARC_BRIDGE.compare_items_batch(req)
    local t0 = GetTime()
    req = type(req) == "table" and req or {}
    local b = __mainObject__.main.modes["BUILD"]
    if not ARC_BRIDGE.state.calcFunc or not ARC_BRIDGE.state.calcBase then
        refresh_warm_calculators()
    end

    local mode = (opt_str(req.mode) or "balanced"):lower()
    local reqSlot = normalize_slot_name(req.slotName)
    local simFair = (req.simulateFairSockets == true)
    local itemsIn = type(req.items) == "table" and req.items or {}

    local useFull = has_multi_full_dps(b)
    local baseMetrics = extract_output_metrics(ARC_BRIDGE.state.calcBase)
    local bossBaseDps = ARC_BRIDGE.state.bossBaseEval and ARC_BRIDGE.state.bossBaseEval.dps or nil
    local bossIdx = ARC_BRIDGE.state.bossSkillIndex

    local out = {}
    local evaluated = 0
    local maxN = math.min(#itemsIn, 10)

    for i = 1, maxN do
        local entry = itemsIn[i]
        local cid = opt_str(entry and entry.id) or tostring(i)
        local rawText = opt_str(entry and entry.rawText) or ""
        if rawText == "" then
            out[#out + 1] = { id = cid, ok = false, slotName = reqSlot or "", modeGainPct = 0, error = "Empty item text" }
        else
            local okParse, item = pcall(function() return new("Item"):Item(rawText) end)
            if not okParse or not item or not item.base then
                out[#out + 1] = { id = cid, ok = false, slotName = reqSlot or "", modeGainPct = 0, error = "PoB2 could not parse reconstructed item" }
            else
                local parsedInfo = extract_parsed_item_info(item)
                local candSlots = get_valid_candidate_slots(b, item, reqSlot)
                if #candSlots == 0 then
                    out[#out + 1] = {
                        id = cid,
                        ok = false,
                        slotName = reqSlot or "",
                        modeGainPct = 0,
                        parsedItem = parsedInfo,
                        error = "Item is not valid for slot " .. tostring(reqSlot or "any"),
                    }
                else
                    local bestEval = nil
                    local bestGain = -1e9
                    for _, sName in ipairs(candSlots) do
                        -- Reject duplicate limit=1 Unique across Ring / Jewel / etc. sibling slots
                        local dupSlot = find_duplicate_limit1_slot(b, item, sName)
                        if not dupSlot then
                            local okEv, ev = pcall(
                                evaluate_item_in_slot, b, item, sName, useFull,
                                baseMetrics, bossBaseDps, bossIdx, parsedInfo.unparsedModCount
                            )
                            if okEv and ev then
                                local g = compute_mode_gain_pct(ev, mode)
                                if not bestEval
                                    or ((ev.verdict ~= "BLOCKED") and (bestEval.verdict == "BLOCKED"))
                                    or ((ev.verdict == "BLOCKED") == (bestEval.verdict == "BLOCKED") and g > bestGain)
                                then
                                    bestGain = g
                                    bestEval = ev
                                end
                            end
                        end
                    end

                    if not bestEval then
                        out[#out + 1] = {
                            id = cid,
                            ok = false,
                            slotName = candSlots[1],
                            modeGainPct = 0,
                            parsedItem = parsedInfo,
                            error = "Slot evaluation failed or unique limit already equipped",
                        }
                    else
                        evaluated = evaluated + 1
                        local fairCompare = nil
                        local finalDelta = bestEval
                        local finalGain = bestGain
                        if simFair then
                            local okF, fc = pcall(
                                simulate_fair_sockets, b, rawText, item, bestEval.slotName, useFull,
                                baseMetrics, bossBaseDps, bossIdx, mode, parsedInfo.unparsedModCount, bestEval
                            )
                            if okF and fc and fc.delta then
                                local fg = compute_mode_gain_pct(fc.delta, mode)
                                -- Gate #3 M3: only attach fairCompare when fair-socketed runes actually improved the item!
                                if fg > finalGain then
                                    fairCompare = fc
                                    finalGain = fg
                                    finalDelta = fc.delta
                                end
                            end
                        end
                        out[#out + 1] = {
                            id = cid,
                            ok = true,
                            slotName = bestEval.slotName,
                            modeGainPct = finalGain,
                            delta = finalDelta,
                            fairCompare = fairCompare,
                            parsedItem = parsedInfo,
                        }
                    end
                end
            end
        end
    end

    ARC_BRIDGE.state.totalCalcs = ARC_BRIDGE.state.totalCalcs + evaluated
    collectgarbage("step", 200)

    return {
        ok = true,
        mode = mode,
        evaluatedCount = evaluated,
        results = out,
        calcMs = safe_u32(GetTime() - t0),
    }
end

local function decode_pob_xml_input(input)
    input = (opt_str(input) or ""):match("^%s*(.-)%s*$") or ""
    if input == "" then
        return nil, nil, "Empty PoB2 code or XML"
    end
    local xmlText = input
    if not xmlText:match("^%s*<") then
        -- Strip all whitespace (copy-pasted codes frequently wrap across lines)
        local compact = input:gsub("%s+", "")
        local b64 = compact:gsub("%-", "+"):gsub("_", "/")
        local pad = (4 - (#b64 % 4)) % 4
        if pad > 0 then b64 = b64 .. string.rep("=", pad) end
        local okDec, raw = pcall(common.base64.decode, b64)
        if not okDec or type(raw) ~= "string" or #raw == 0 then
            return nil, nil, "Invalid base64 in PoB2 share code"
        end
        local inflated, err = Inflate(raw)
        if not inflated then
            return nil, nil, "Failed to inflate PoB2 share code: " .. tostring(err)
        end
        xmlText = inflated
    end
    local parsedXml, xmlErr = common.xml.ParseXML(xmlText)
    if not parsedXml or xmlErr then
        return nil, nil, "Invalid PoB2 XML: " .. tostring(xmlErr or "parse failed")
    end
    local rootNode = parsedXml[1]
    local rootElem = rootNode and rootNode.elem
    if rootElem ~= "PathOfBuilding2" then
        return nil, nil, "Unsupported XML root element: " .. tostring(rootElem) .. " (expected PathOfBuilding2)"
    end
    return xmlText, rootNode, nil
end

local function is_bundled_tree_version(tv)
    if type(tv) ~= "string" or not tv:match("^[%w_]+$") then return false end
    local tf = io.open("TreeData/" .. tv .. "/tree.lua", "r")
    if tf then
        tf:close()
        return true
    end
    return false
end

function ARC_BRIDGE.import_pob_xml(req)
    local t0 = GetTime()
    req = type(req) == "table" and req or {}
    local name = opt_str(req.name) or "Imported PoB2 Build"
    local xmlText, rootNode, decErr = decode_pob_xml_input(req.codeOrXml)
    if decErr then
        return { error = decErr }
    end
    local explicitXmlConfigKeys = extract_xml_config_keys(rootNode)

    -- Pre-validate active spec treeVersion AND ensure any <Gem skillMinion="..."/> referenced by a
    -- Spectre or Companion gem is present in <Build>'s <Spectre>/<BeastCompanion> list so
    -- CalcActiveSkill.lua never wipes skillMinion/skillMinionSkill on community XMLs that omit it.
    local needsXmlRewrite = false
    local buildNode = nil
    local skillsNode = nil
    for _, child in ipairs(rootNode) do
        if type(child) == "table" then
            if child.elem == "Build" then
                buildNode = child
            elseif child.elem == "Skills" then
                skillsNode = child
            elseif child.elem == "Tree" then
                local specs = {}
                for _, spec in ipairs(child) do
                    if type(spec) == "table" and spec.elem == "Spec" then
                        specs[#specs + 1] = spec
                    end
                end
                local activeIdx = math.max(1, math.min(#specs, tonumber(child.attrib and child.attrib.activeSpec) or 1))
                for idx, spec in ipairs(specs) do
                    local tv = tostring((spec.attrib and spec.attrib.treeVersion) or "0_1")
                    if not tv:match("^[%w_]+$") then
                        return { error = "Invalid PoB2 treeVersion '" .. tv .. "' in XML" }
                    end
                    if not is_bundled_tree_version(tv) then
                        if idx == activeIdx then
                            return { error = "Unsupported PoB2 treeVersion '" .. tv .. "' in XML (bundled: 0_4, 0_5, 1_0)" }
                        else
                            spec.attrib = spec.attrib or {}
                            spec.attrib.treeVersion = latestTreeVersion or "1_0"
                            needsXmlRewrite = true
                        end
                    end
                end
            end
        end
    end
    if buildNode and skillsNode then
        local knownSpectres = {}
        local knownBeasts = {}
        for _, ch in ipairs(buildNode) do
            if type(ch) == "table" and ch.attrib and type(ch.attrib.id) == "string" then
                if ch.elem == "Spectre" then
                    knownSpectres[ch.attrib.id] = true
                elseif ch.elem == "BeastCompanion" then
                    knownBeasts[ch.attrib.id] = true
                end
            end
        end
        local function scan_skill_for_minions(sk)
            if type(sk) ~= "table" then return end
            for _, g in ipairs(sk) do
                if type(g) == "table" and g.elem == "Gem" and g.attrib then
                    local sm = opt_str(g.attrib.skillMinion) or opt_str(g.attrib.skillMinionCalcs)
                    if sm then
                        local sid = tostring(g.attrib.skillId or "")
                        local ns = tostring(g.attrib.nameSpec or "")
                        if sid == "SummonSpectrePlayer" or ns:match("^Spectre:") or ns:match("^Spectre$") then
                            if not knownSpectres[sm] then
                                knownSpectres[sm] = true
                                buildNode[#buildNode + 1] = { elem = "Spectre", attrib = { id = sm } }
                                needsXmlRewrite = true
                            end
                        elseif sid == "SummonBeastPlayer" or ns:match("^Companion:") or ns:match("^Tame Beast") then
                            if not knownBeasts[sm] then
                                knownBeasts[sm] = true
                                buildNode[#buildNode + 1] = { elem = "BeastCompanion", attrib = { id = sm } }
                                needsXmlRewrite = true
                            end
                        end
                    end
                end
            end
        end
        for _, ch in ipairs(skillsNode) do
            if type(ch) == "table" then
                if ch.elem == "Skill" then
                    scan_skill_for_minions(ch)
                elseif ch.elem == "SkillSet" then
                    for _, sk in ipairs(ch) do
                        if type(sk) == "table" and sk.elem == "Skill" then
                            scan_skill_for_minions(sk)
                        end
                    end
                end
            end
        end
    end
    if needsXmlRewrite and common.xml and common.xml.ComposeXML then
        local okComp, composed = pcall(common.xml.ComposeXML, rootNode)
        if okComp and type(composed) == "string" and #composed > 0 then
            xmlText = composed
        end
    end

    if GlobalCache and GlobalCache.cachedData then
        wipeGlobalCache()
    end
    __mainObject__.promptMsg = nil
    if __mainObject__.main and __mainObject__.main.popups then
        wipeTable(__mainObject__.main.popups)
    end

    -- Pass convertBuild = true (5th arg) so older targetVersion builds auto-convert without modal popups
    __mainObject__.main:SetMode("BUILD", false, name, xmlText, true)
    runCallback("OnFrame")

    if __mainObject__.promptMsg or __mainObject__.main.mode ~= "BUILD" then
        local msg = tostring(__mainObject__.promptMsg or "PoB2 exited BUILD mode during import")
        __mainObject__.promptMsg = nil
        if __mainObject__.main and __mainObject__.main.popups then
            wipeTable(__mainObject__.main.popups)
        end
        -- Recover VM cleanly back into a valid BUILD mode so subsequent calls never crash!
        arc_new_build()
        ARC_BRIDGE.state.calcFunc = nil
        ARC_BRIDGE.state.calcBase = nil
        ARC_BRIDGE.state.mainEnv = nil
        ARC_BRIDGE.state.bossCalcBase = nil
        ARC_BRIDGE.state.bossProfile = nil
        ARC_BRIDGE.state.bossEvalContext = nil
        ARC_BRIDGE.state.bossBaseEval = nil
        return { error = "PoB2 XML import error: " .. msg }
    end

    local b = __mainObject__.main.modes["BUILD"]
    build = b

    -- v7.0.7: Auto-convert older bundled PoE 2 trees (0_4 / 0_5) to latestTreeVersion (1_0)
    -- so imported passive node IDs align 1-to-1 with our live 1_0 passive tree atlas!
    local convertedFrom = nil
    if b.spec and b.spec.treeVersion and latestTreeVersion and b.spec.treeVersion ~= latestTreeVersion and b.treeTab and b.treeTab.ConvertToVersion then
        local prevVer = tostring(b.spec.treeVersion)
        local okConv = pcall(function()
            b.treeTab:ConvertToVersion(latestTreeVersion, true, false)
        end)
        if okConv and b.spec and b.spec.treeVersion == latestTreeVersion then
            convertedFrom = prevVer
            runCallback("OnFrame")
        end
        __mainObject__.promptMsg = nil
        if __mainObject__.main and __mainObject__.main.popups then
            wipeTable(__mainObject__.main.popups)
        end
    end

    ARC_BRIDGE.state.mirroredSwapSlots = false
    ARC_BRIDGE.state.clearSkillIndex = b.mainSocketGroup or 1
    ARC_BRIDGE.state.bossSkillIndex = nil
    refresh_warm_calculators()

    -- Extract allocated passive nodes + Weapon Set I/II bindings, and preserve hidden campaign
    -- quest reward nodes + variant overrides separately so re-syncs keep +Spirit/+Res/+Life!
    local nodeIds = {}
    local questRewardNodeIds = {}
    local passiveWeaponSets = {}
    for nid, node in pairs(b.spec.allocNodes or {}) do
        if type(node) == "table" and node.type ~= "ClassStart" and node.type ~= "AscendClassStart" then
            if is_exportable_tree_node(node) then
                nodeIds[#nodeIds + 1] = nid
                if node.allocMode == 1 or node.allocMode == 2 then
                    passiveWeaponSets[tostring(nid)] = node.allocMode
                end
            elseif node.isQuestReward or (node.isFreeAllocate and not (node.ascendancyName and node.ascendancyName ~= "")) then
                questRewardNodeIds[#questRewardNodeIds + 1] = nid
            end
        end
    end
    table.sort(nodeIds)
    table.sort(questRewardNodeIds)

    -- Extract Str/Dex/Int attribute node overrides + multiple-choice quest variant overrides
    local attrOverrides = {}
    local variantOverrides = {}
    for nid, ov in pairs(b.spec.hashOverrides or {}) do
        if type(ov) == "table" then
            if ov.isAttribute and ov.dn then
                attrOverrides[tostring(nid)] = tostring(ov.dn)
            elseif ov.isMultipleChoiceVariant and ov.variantEffectId then
                local effId = opt_num(ov.variantEffectId)
                if effId and effId > 0 then
                    variantOverrides[tostring(nid)] = math.floor(effId)
                end
            end
        end
    end

    local itemsBySlot = {}
    for sName, slot in pairs(b.itemsTab.slots or {}) do
        local item = slot.selItemId and b.itemsTab.items[slot.selItemId]
        if item and item.raw and item.raw ~= "" then
            itemsBySlot[sName] = item.raw
        end
    end

    local skillSummaries = {}
    for idx, sg in ipairs(b.skillsTab.socketGroupList or {}) do
        local gems = {}
        for _, g in ipairs(sg.gemList or {}) do
            gems[#gems + 1] = serialize_gem_obj(g)
        end
        local wSet = 0
        if sg.set1 == true and sg.set2 == false and sg.set3 ~= true then wSet = 1
        elseif sg.set1 == false and sg.set2 == true and sg.set3 ~= true then wSet = 2
        elseif sg.set1 == false and sg.set2 == false and sg.set3 == true then wSet = 3 end
        skillSummaries[#skillSummaries + 1] = {
            index = idx,
            label = sg.label or "",
            enabled = sg.enabled ~= false,
            isMain = (idx == (b.mainSocketGroup or 1)),
            isBoss = false,
            includeInFullDPS = (sg.includeInFullDPS == true),
            weaponSet = wSet,
            gems = gems,
        }
    end

    -- v7.3: Extract imported <Config> scalar combat inputs & customMods (from customModsList and/or input.customMods)
    local importedConfigInputs = extract_imported_config_inputs(b, explicitXmlConfigKeys)
    ARC_BRIDGE.state.importedConfigInputs = next(importedConfigInputs) and importedConfigInputs or nil
    local customModLines = extract_custom_mods(b)
    local importedCustomMods = nil
    if #customModLines > 0 then
        importedCustomMods = truncate_utf8_bytes(table.concat(customModLines, "\n"), 16384)
    end

    ARC_BRIDGE.state.lastSyncMs = GetTime() - t0
    return {
        sheet = ARC_BRIDGE.get_character_sheet(),
        passiveNodeIds = nodeIds,
        passiveWeaponSets = passiveWeaponSets,
        attributeOverrides = attrOverrides,
        questRewardNodeIds = questRewardNodeIds,
        variantOverrides = variantOverrides,
        equippedGearRaw = itemsBySlot,
        skills = skillSummaries,
        customMods = importedCustomMods,
        importedConfigInputs = importedConfigInputs,
        specTitle = opt_str(b.spec and b.spec.title),
        convertedFromTreeVersion = convertedFrom,
        importMs = safe_u32(GetTime() - t0),
    }
end

local TARGET_SLOT_ORDER = {
    ["Weapon 1"] = 1,
    ["Weapon 2"] = 2,
    ["Weapon 1 Swap"] = 3,
    ["Weapon 2 Swap"] = 4,
    ["Weapon 1 Set 3"] = 5,
    ["Weapon 2 Set 3"] = 6,
    ["Helmet"] = 7,
    ["Body Armour"] = 8,
    ["Gloves"] = 9,
    ["Boots"] = 10,
    ["Amulet"] = 11,
    ["Ring 1"] = 12,
    ["Ring 2"] = 13,
    ["Ring 3"] = 14,
    ["Belt"] = 15,
    ["Flask 1"] = 16,
    ["Flask 2"] = 17,
    ["Charm 1"] = 18,
    ["Charm 2"] = 19,
    ["Charm 3"] = 20,
    ["Charm 4"] = 21,
    ["Charm 5"] = 22,
    ["Charm 6"] = 23,
    ["Arm 1"] = 24,
    ["Arm 2"] = 25,
    ["Leg 1"] = 26,
    ["Leg 2"] = 27,
    ["Prospero's Coin 1"] = 28,
    ["Prospero's Coin 2"] = 29,
}

local TARGET_STRIP_SPEC_NAMES = {
    ["Unique ID"] = true,
    ["Base Type Id"] = true,
    ["Item Level"] = true,
    ["LevelReq"] = true,
    ["Level"] = true,
    ["Str"] = true,
    ["Dex"] = true,
    ["Int"] = true,
    ["Crafted"] = true,
    ["Implicit"] = true,
    ["Prefix"] = true,
    ["Suffix"] = true,
    ["Version"] = true,
    ["Selected Version"] = true,
    ["Base Variant"] = true,
    ["Selected Base Variant"] = true,
    ["Variant"] = true,
    ["Selected Variant"] = true,
    ["Selected Variant Group"] = true,
    ["Has Alt Variant"] = true,
    ["Has Alt Variant Two"] = true,
    ["Has Alt Variant Three"] = true,
    ["Has Alt Variant Four"] = true,
    ["Has Alt Variant Five"] = true,
    ["Selected Alt Variant"] = true,
    ["Selected Alt Variant Two"] = true,
    ["Selected Alt Variant Three"] = true,
    ["Selected Alt Variant Four"] = true,
    ["Selected Alt Variant Five"] = true,
    ["Allow Duplicate Variants"] = true,
    ["Has Variants"] = true,
    ["Selected Variants"] = true,
    ["League"] = true,
    ["Source"] = true,
    ["Upgrade"] = true,
    ["Unreleased"] = true,
    ["Note"] = true,
    ["Item Class"] = true,
    ["Rarity"] = true,
    ["Armour"] = true,
    ["Evasion"] = true,
    ["Evasion Rating"] = true,
    ["Energy Shield"] = true,
    ["Ward"] = true,
    ["Runic Ward"] = true,
    ["Physical Damage"] = true,
    ["Elemental Damage"] = true,
    ["Chaos Damage"] = true,
    ["Fire Damage"] = true,
    ["Cold Damage"] = true,
    ["Lightning Damage"] = true,
    ["Critical Hit Chance"] = true,
    ["Critical Strike Chance"] = true,
    ["Critical Hit Range"] = true,
    ["Attacks per Second"] = true,
    ["Reload Time"] = true,
    ["Weapon Range"] = true,
    ["Chance to Block"] = true,
    ["Block chance"] = true,
    ["Block Chance"] = true,
    ["Cluster Jewel Skill"] = true,
    ["Cluster Jewel Node Count"] = true,
    ["Requires"] = true,
    ["Class"] = true,
}

local TARGET_STRIP_MOD_SUFFIXES = {
    implicit = true,
    enchant = true,
    rune = true,
    fractured = true,
    crafted = true,
    desecrated = true,
    mutated = true,
    unscalable = true,
    custom = true,
}

local TARGET_PRESERVE_SPEC_NAMES = {
    ["Quality"] = true,
    ["Sockets"] = true,
    ["Spirit"] = true,
    ["Charm Slots"] = true,
    ["Catalyst"] = true,
    ["CatalystQuality"] = true,
    ["Radius"] = true,
    ["Limited to"] = true,
    ["Talisman Tier"] = true,
}

local function apply_mod_range_fast(line, rangeSpec)
    if not line:find("(", 1, true) then return line end
    local r = 0.5
    if type(rangeSpec) == "string" and rangeSpec ~= "" then
        if rangeSpec:find(",", 1, true) then
            local tbl = {}
            for tok in rangeSpec:gmatch("[^,]+") do
                tbl[#tbl + 1] = tonumber(tok) or 0.5
            end
            if #tbl > 0 then r = tbl end
        else
            r = tonumber(rangeSpec) or 0.5
        end
    elseif type(rangeSpec) == "number" then
        r = rangeSpec
    end
    if itemLib and type(itemLib.applyRange) == "function" then
        local ok, applied = pcall(itemLib.applyRange, line, r)
        if ok and type(applied) == "string" then
            return applied
        end
    end
    local idx = 0
    return (line:gsub("([%+-]?)%((%-?%d+%.?%d*)%-(%-?%d+%.?%d*)%)", function(sign, mn, mx)
        idx = idx + 1
        local rr = (type(r) == "table") and (r[idx] or 0.5) or r
        local a, c = tonumber(mn), tonumber(mx)
        if not a or not c then return sign .. "(" .. mn .. "-" .. mx .. ")" end
        local val = a + rr * (c - a)
        if math.abs(val - math.floor(val + 0.5)) < 1e-4 then
            val = math.floor(val + 0.5)
        else
            val = math.floor(val * 100 + 0.5) / 100
        end
        if sign == "-" then val = -val end
        return ((sign == "+" and val > 0) and "+" or "") .. tostring(val)
    end))
end

local function lookup_item_base_fast(baseName, dataRef)
    if not baseName or baseName == "" or not dataRef then return nil end
    local byName = dataRef.itemBasesByName
    if type(byName) ~= "table" then return nil end
    local clean = baseName:gsub("^Superior ", "")
    local list = byName[clean] or byName[clean:gsub(" %(.+%)$", "")]
    if list and list[1] then return list[1] end
    if type(dataRef.renamedBases) == "table" then
        local renamed = dataRef.renamedBases[clean]
        if renamed and byName[renamed] and byName[renamed][1] then
            return byName[renamed][1]
        end
    end
    return nil
end

local function infer_item_type_from_slot(slotName, itemClassHeader)
    local s = opt_str(slotName) or ""
    if s:find("^Jewel") or s:find("Abyssal Socket", 1, true) then return "Jewel" end
    if s:find("^Ring") then return "Ring" end
    if s:find("^Flask") then return "Flask" end
    if s:find("^Charm") then return "Charm" end
    if s == "Helmet" or s == "Body Armour" or s == "Gloves" or s == "Boots" or s == "Amulet" or s == "Belt" then
        return s
    end
    if opt_str(itemClassHeader) then
        local c = itemClassHeader
        if c:sub(-1) == "s" and c ~= "Boots" and c ~= "Gloves" and c ~= "Focus" then
            c = c:sub(1, -2)
        end
        return c
    end
    if s:find("^Weapon") then return "Weapon" end
    return ""
end

local function score_target_key_mod(text)
    local lo = text:lower()
    local sc = 0
    if lo:find("level of", 1, true) or lo:find("spirit", 1, true) or lo:find("additional arrow", 1, true)
        or lo:find("additional projectile", 1, true) or lo:find("damage as extra", 1, true)
        or lo:find("extra damage", 1, true) or lo:find("allocates ", 1, true) then
        sc = sc + 30
    end
    if lo:find("physical damage", 1, true) or lo:find("fire damage", 1, true) or lo:find("cold damage", 1, true)
        or lo:find("lightning damage", 1, true) or lo:find("chaos damage", 1, true) or lo:find("spell damage", 1, true)
        or lo:find("attack speed", 1, true) or lo:find("cast speed", 1, true) or lo:find("movement speed", 1, true)
        or lo:find("skill speed", 1, true) or lo:find("critical", 1, true) or lo:find("minion", 1, true) then
        sc = sc + 25
    end
    if lo:find("maximum life", 1, true) or lo:find("energy shield", 1, true) or lo:find("maximum mana", 1, true)
        or lo:find("resistance", 1, true) or lo:find("armour", 1, true) or lo:find("evasion", 1, true)
        or lo:find("block", 1, true) or lo:find("deflect", 1, true) or lo:find("leech", 1, true)
        or lo:find("regenerat", 1, true) or lo:find("damage taken", 1, true) then
        sc = sc + 20
    end
    if lo:find("strength", 1, true) or lo:find("dexterity", 1, true) or lo:find("intelligence", 1, true)
        or lo:find("attributes", 1, true) or lo:find("accuracy", 1, true) or lo:find("charm", 1, true)
        or lo:find("aura", 1, true) or lo:find("presence", 1, true) or lo:find("grants skill", 1, true)
        or lo:find("area of effect", 1, true) or lo:find("cooldown", 1, true) then
        sc = sc + 15
    end
    if lo:find("light radius", 1, true) or lo:find("rarity of items", 1, true)
        or lo:find("reduced attribute requirements", 1, true) or lo:find("stun threshold", 1, true)
        or lo:find("thorns", 1, true) then
        sc = sc - 15
    end
    return sc
end

-- Pure read-only fast PoB2 XML item summarizer & cleaner (zero new("Item") allocations!).
local function summarize_target_item_raw(slotName, rawText, xmlAttrib, dataRef)
    slotName = opt_str(slotName) or ""
    rawText = type(rawText) == "string" and rawText or ""
    local rawLines = {}
    for ln in rawText:gmatch("[^\r\n]+") do
        local t = ln:match("^%s*(.-)%s*$")
        if t and t ~= "" then
            rawLines[#rawLines + 1] = t
        end
    end

    -- Pass 1: resolve active variant / alt variant / version / base selections
    local selectedVariants = {}
    local selectedVariantGroups = {}
    local selectedVersion = nil
    local selectedBase = nil
    local hasVariants = false
    if type(xmlAttrib) == "table" then
        for _, attrKey in ipairs({ "variant", "variantAlt", "variantAlt2", "variantAlt3", "variantAlt4", "variantAlt5" }) do
            local vn = tonumber(xmlAttrib[attrKey])
            if vn and vn > 0 then
                selectedVariants[math.floor(vn)] = true
            end
        end
    end
    for _, ln in ipairs(rawLines) do
        if ln:match("^Variant:%s*") then
            hasVariants = true
        else
            local sv = ln:match("^Selected Variant:%s*(%d+)")
            if sv then
                selectedVariants[tonumber(sv)] = true
            else
                local sav = ln:match("^Selected Alt Variant[^:]*:%s*(%d+)")
                if sav then
                    selectedVariants[tonumber(sav)] = true
                else
                    local sver = ln:match("^Selected Version:%s*(%d+)")
                    if sver then
                        selectedVersion = tonumber(sver)
                    else
                        local sb = ln:match("^Selected Base Variant:%s*(%d+)")
                        if sb then
                            selectedBase = tonumber(sb)
                        else
                            local grpId, grpVar = ln:match("^Selected Variant Group:%s*(%d+)%s*=%s*(%d+)")
                            if grpId and grpVar then
                                local gNum, vNum = tonumber(grpId), tonumber(grpVar)
                                selectedVariantGroups[gNum] = vNum
                                selectedVariants[vNum] = true
                            end
                        end
                    end
                end
            end
        end
    end
    if hasVariants and not next(selectedVariants) then
        selectedVariants[1] = true
    end

    local function parse_id_set(spec)
        local ids = {}
        for tok in (spec or ""):gmatch("%d+") do
            ids[tonumber(tok)] = true
        end
        return ids
    end

    local function line_matches_variants(ln)
        local verSpec = ln:match("{version:([^}]*)}")
        if verSpec and selectedVersion then
            local set = parse_id_set(verSpec)
            if not set[selectedVersion] then return false end
        end
        local baseSpec = ln:match("{base:([^}]*)}")
        if baseSpec and selectedBase then
            local set = parse_id_set(baseSpec)
            if not set[selectedBase] then return false end
        end
        local varSpec = ln:match("{variant:([^}]*)}")
        local grpSpec = ln:match("{group:([^}]*)}")
        if grpSpec and varSpec and next(selectedVariantGroups) then
            local gSet = parse_id_set(grpSpec)
            local vSet = parse_id_set(varSpec)
            local okGrp = false
            for gId in pairs(gSet) do
                local selV = selectedVariantGroups[gId]
                if selV and vSet[selV] then
                    okGrp = true
                    break
                end
            end
            if not okGrp then return false end
        elseif varSpec and next(selectedVariants) then
            local vSet = parse_id_set(varSpec)
            local okVar = false
            for vId in pairs(vSet) do
                if selectedVariants[vId] then
                    okVar = true
                    break
                end
            end
            if not okVar then return false end
        end
        return true
    end

    -- Pass 2: parse Item Class, Rarity, Title, Base Name
    local l = 1
    local itemClassHeader = nil
    local rarity = "NORMAL"
    while rawLines[l] do
        local ln = rawLines[l]
        local ic = ln:match("^Item Class:%s*(.+)$")
        if ic then
            itemClassHeader = ic:match("^%s*(.-)%s*$")
            l = l + 1
        else
            local rar = ln:match("^Rarity:%s*(%a+)")
            if rar then
                rarity = rar:upper()
                if rarity == "RELIC" or rarity == "FOIL" then rarity = "UNIQUE" end
                if rarity ~= "UNIQUE" and rarity ~= "RARE" and rarity ~= "MAGIC" and rarity ~= "NORMAL" then
                    rarity = "NORMAL"
                end
                l = l + 1
            elseif ln == "--------" then
                l = l + 1
            else
                break
            end
        end
    end

    local function looks_like_header_spec(ln)
        if not ln or ln == "--------" then return true end
        if ln:match("^Requires ") or ln:match("^Requirements:") then return true end
        local sn = ln:match("^([%a %(%)]+):%s*")
        if sn and (TARGET_STRIP_SPEC_NAMES[sn] or TARGET_PRESERVE_SPEC_NAMES[sn] or sn == "Implicits" or sn == "Rune" or sn:match("^Quality %(")) then
            return true
        end
        return false
    end

    local title = ""
    local baseName = ""
    if rawLines[l] and not looks_like_header_spec(rawLines[l]) then
        title = (rawLines[l]:gsub("%b{}", ""):match("^%s*(.-)%s*$")) or ""
        l = l + 1
        if rarity == "UNIQUE" or rarity == "RARE" then
            if rawLines[l] and not looks_like_header_spec(rawLines[l]) then
                local tagKind = rawLines[l]:match("^{(%a+):")
                if tagKind == "base" or tagKind == "variant" or tagKind == "version" or tagKind == "group" then
                    while rawLines[l] and rawLines[l]:match("^{") and not looks_like_header_spec(rawLines[l]) do
                        local candBase = (rawLines[l]:gsub("%b{}", ""):match("^%s*(.-)%s*$")) or ""
                        if line_matches_variants(rawLines[l]) and candBase ~= "" then
                            baseName = candBase
                        end
                        l = l + 1
                    end
                else
                    local candBase = (rawLines[l]:gsub("%b{}", ""):match("^%s*(.-)%s*$")) or ""
                    local knownTitleBase = (rarity == "UNIQUE") and lookup_item_base_fast(title, dataRef) or nil
                    local knownNextBase = lookup_item_base_fast(candBase, dataRef)
                    if knownTitleBase and not knownNextBase then
                        baseName = knownTitleBase.name
                    else
                        baseName = candBase
                        l = l + 1
                    end
                end
            end
            if baseName == "" then
                baseName = title
            end
        else
            local foundBase = lookup_item_base_fast(title, dataRef)
            if foundBase then
                baseName = foundBase.name
            elseif rarity == "MAGIC" and dataRef and type(dataRef.itemBasesByName) == "table" then
                local noSuffix = title:gsub(" of .+$", "")
                local noSup = noSuffix:gsub("^Superior ", "")
                local b2 = lookup_item_base_fast(noSup, dataRef)
                if b2 then
                    baseName = b2.name
                else
                    local bestLen, bestName = -1, nil
                    for bName in pairs(dataRef.itemBasesByName) do
                        local sPos, ePos = title:find(bName, 1, true)
                        if sPos and ePos and (ePos - sPos) > bestLen then
                            bestLen = ePos - sPos
                            bestName = bName
                        end
                    end
                    baseName = bestName or title:gsub("^Superior ", "")
                end
            else
                baseName = title:gsub("^Superior ", "")
            end
        end
    end

    -- Pass 3: classify remaining header lines, runes, anoint, implicits, explicits, footer flags
    local preservedHeaders = {}
    local runeHeaders = {}
    local runeModLinesClean = {}
    local anoint = nil
    local implicitRawLines = {}
    local explicitRawLines = {}
    local keyModCandidates = {}
    local footerFlags = {}
    local seenFooter = {}
    local implicitsRemaining = 0
    local seenImplicitsHeader = false
    local inReminder = false

    while l <= #rawLines do
        local ln = rawLines[l]
        l = l + 1

        if inReminder then
            if ln:match("%)$") then inReminder = false end
        elseif ln == "--------" or ln == "Requirements:" or ln == "Unidentified"
            or ln == "Desecrated Prefix" or ln == "Desecrated Suffix"
            or ln == "Prefixes:" or ln == "Suffixes:" or ln == "Foil Unique"
            or ln:match("^{ ") then
            -- Skip structural / advanced-copy metadata separators
        elseif ln == "Corrupted" or ln == "Twice Corrupted" or ln == "Sanctified" or ln == "Mirrored" then
            if not seenFooter[ln] then
                seenFooter[ln] = true
                footerFlags[#footerFlags + 1] = ln
            end
        elseif ln:match("^%(%a") then
            if not ln:match("%)$") then inReminder = true end
        elseif ln:match("^Recovers .+ over .+ Seconds?$")
            or ln:match("^Consumes %d+.- of %d+.- Charges on use$")
            or ln:match("^Currently has %d+ Charges$") then
            -- Skip in-game flask state lines
        elseif ln:match("^Requires Class%s+.+") then
            preservedHeaders[#preservedHeaders + 1] = ln
        elseif ln:match("^Requires:?%s+Level") or ln:match("^Requires:?%s+%d+") then
            -- Skip requirement lines
        else
            local specName, specVal = ln:match("^([%a %(%)]+):%s*(.*)$")
            if specName == "Implicits" then
                implicitsRemaining = tonumber(specVal) or 0
                seenImplicitsHeader = true
            elseif specName == "Rune" then
                local rn = (specVal or ""):match("^%s*(.-)%s*$") or ""
                if rn ~= "" and rn ~= "None" then
                    preservedHeaders[#preservedHeaders + 1] = "Rune: " .. rn
                    if #runeHeaders < 6 then
                        runeHeaders[#runeHeaders + 1] = rn
                    end
                end
            elseif specName and (TARGET_PRESERVE_SPEC_NAMES[specName] or specName:match("^Quality %(%a+ Modifiers%)$")) then
                preservedHeaders[#preservedHeaders + 1] = ln
            elseif specName and TARGET_STRIP_SPEC_NAMES[specName] then
                -- Strip PoB-only and recomputed display headers
            else
                -- Check for variant-tagged alternate base lines placed before Implicits
                local isTaggedBaseLine = false
                if not seenImplicitsHeader and ln:match("^{") then
                    local strippedBase = (ln:gsub("%b{}", ""):match("^%s*(.-)%s*$")) or ""
                    local matchedBase = lookup_item_base_fast(strippedBase, dataRef)
                    if matchedBase then
                        isTaggedBaseLine = true
                        if line_matches_variants(ln) then
                            baseName = matchedBase.name
                        end
                    end
                end

                if not isTaggedBaseLine then
                    local inImplicitBlock = (implicitsRemaining > 0)
                    if inImplicitBlock then
                        implicitsRemaining = implicitsRemaining - 1
                    end
                    local isDisabled = (ln:find("{disabled}", 1, true) ~= nil)
                    if not isDisabled and line_matches_variants(ln) then
                        local rangeSpec = ln:match("{range:([^}]+)}")
                        local isRune = (ln:find("{rune}", 1, true) ~= nil) or (ln:find("(rune)", 1, true) ~= nil)
                        local isEnchant = (ln:find("{enchant}", 1, true) ~= nil) or (ln:find("(enchant)", 1, true) ~= nil)
                        local isImplicitFlag = (ln:find("{implicit}", 1, true) ~= nil) or (ln:find("(implicit)", 1, true) ~= nil)
                        local isFractured = (ln:find("{fractured}", 1, true) ~= nil) or (ln:find("(fractured)", 1, true) ~= nil)
                        local isDesecrated = (ln:find("{desecrated}", 1, true) ~= nil) or (ln:find("(desecrated)", 1, true) ~= nil)
                        local isMutated = (ln:find("{mutated}", 1, true) ~= nil) or (ln:find("(mutated)", 1, true) ~= nil)

                        local clean = (ln:gsub("%b{}", ""):match("^%s*(.-)%s*$")) or ""
                        local prev
                        repeat
                            prev = clean
                            clean = clean:gsub("%s*%((%l+)%)%s*$", function(tag)
                                if TARGET_STRIP_MOD_SUFFIXES[tag] then return "" end
                                return false
                            end)
                        until clean == prev
                        clean = clean:match("^%s*(.-)%s*$") or ""
                        clean = apply_mod_range_fast(clean, rangeSpec)

                        if clean ~= "" then
                            local allocName = clean:match("^Allocates%s+(.+)$")
                            if allocName and (isEnchant or inImplicitBlock or isImplicitFlag or slotName == "Amulet") then
                                anoint = allocName:match("^%s*(.-)%s*$")
                                implicitRawLines[#implicitRawLines + 1] = clean .. " (enchant)"
                            elseif isRune then
                                implicitRawLines[#implicitRawLines + 1] = "{rune}" .. clean
                                if #runeModLinesClean < 6 then
                                    runeModLinesClean[#runeModLinesClean + 1] = clean
                                end
                            elseif isEnchant then
                                implicitRawLines[#implicitRawLines + 1] = clean .. " (enchant)"
                                keyModCandidates[#keyModCandidates + 1] = {
                                    text = clean,
                                    score = score_target_key_mod(clean),
                                    idx = #keyModCandidates + 1,
                                }
                            elseif isImplicitFlag or inImplicitBlock then
                                implicitRawLines[#implicitRawLines + 1] = clean .. " (implicit)"
                                keyModCandidates[#keyModCandidates + 1] = {
                                    text = clean,
                                    score = score_target_key_mod(clean),
                                    idx = #keyModCandidates + 1,
                                }
                            else
                                local rawLine = clean
                                if isFractured then rawLine = rawLine .. " (fractured)" end
                                if isDesecrated then rawLine = rawLine .. " (desecrated)" end
                                if isMutated then rawLine = rawLine .. " (mutated)" end
                                explicitRawLines[#explicitRawLines + 1] = rawLine
                                keyModCandidates[#keyModCandidates + 1] = {
                                    text = clean,
                                    score = score_target_key_mod(clean),
                                    idx = #keyModCandidates + 1,
                                }
                            end
                        end
                    end
                end
            end
        end
    end

    local resolvedBaseObj = lookup_item_base_fast(baseName, dataRef)
    local itemType = (resolvedBaseObj and opt_str(resolvedBaseObj.type)) or infer_item_type_from_slot(slotName, itemClassHeader)
    local runes = (#runeHeaders > 0) and runeHeaders or runeModLinesClean

    local keyMods = {}
    if #keyModCandidates <= 6 then
        for _, c in ipairs(keyModCandidates) do
            keyMods[#keyMods + 1] = c.text
        end
    else
        table.sort(keyModCandidates, function(a, b2)
            if a.score ~= b2.score then return a.score > b2.score end
            return a.idx < b2.idx
        end)
        for i = 1, 6 do
            keyMods[#keyMods + 1] = keyModCandidates[i].text
        end
    end

    -- Assemble clean PoE 2 raw text with "--------" section separators matching pob.rs & app.js:parsePoE2Item
    local rawSections = {}
    local headerBlock = {}
    if opt_str(itemClassHeader) then
        headerBlock[#headerBlock + 1] = "Item Class: " .. itemClassHeader
    end
    headerBlock[#headerBlock + 1] = "Rarity: " .. rarity
    if title ~= "" then
        headerBlock[#headerBlock + 1] = title
    end
    if (rarity == "UNIQUE" or rarity == "RARE") and baseName ~= "" and baseName ~= title then
        headerBlock[#headerBlock + 1] = baseName
    end
    if #headerBlock > 0 then
        rawSections[#rawSections + 1] = table.concat(headerBlock, "\n")
    end
    if #preservedHeaders > 0 then
        rawSections[#rawSections + 1] = table.concat(preservedHeaders, "\n")
    end
    if #implicitRawLines > 0 then
        rawSections[#rawSections + 1] = table.concat(implicitRawLines, "\n")
    end
    if #explicitRawLines > 0 then
        rawSections[#rawSections + 1] = table.concat(explicitRawLines, "\n")
    end
    if #footerFlags > 0 then
        rawSections[#rawSections + 1] = table.concat(footerFlags, "\n")
    end

    return {
        slotName = slotName,
        title = title,
        baseName = baseName,
        rarity = rarity,
        itemType = itemType,
        anoint = opt_str(anoint),
        runes = runes,
        keyMods = keyMods,
        raw = table.concat(rawSections, "\n--------\n"),
    }
end

-- v7.3: Pure read-only PoB2 XML / share code full Target Build inspector.
-- Extracts ALL tree specs (up to 12, auto-converted to 1_0), skillSets (up to 12, with count/skillMinion/skillMinionSkill),
-- itemSets (up to 12, with fast clean summaries + compare-ready raw text), targetAnoint, targetJewels, and notes
-- WITHOUT ever mutating the live build!
function ARC_BRIDGE.inspect_pob_tree(req)
    local t0 = GetTime()
    req = type(req) == "table" and req or {}
    local _, rootNode, decErr = decode_pob_xml_input(req.codeOrXml)
    if decErr then
        return { ok = false, error = decErr }
    end

    local level = 0
    local className = ""
    local ascendClassName = ""
    local mainSocketGroup = 1
    local rawSpecs = {}
    local activeIdx = 1
    local itemCount = 0
    local itemsXml = nil
    local itemsById = {}
    local skillsXml = nil
    local notesText = nil

    for _, child in ipairs(rootNode) do
        if type(child) == "table" then
            if child.elem == "Build" and type(child.attrib) == "table" then
                level = tonumber(child.attrib.level) or 0
                className = opt_str(child.attrib.className) or ""
                ascendClassName = opt_str(child.attrib.ascendClassName) or ""
                mainSocketGroup = tonumber(child.attrib.mainSocketGroup) or 1
            elseif child.elem == "Tree" then
                activeIdx = tonumber(child.attrib and child.attrib.activeSpec) or 1
                for _, sp in ipairs(child) do
                    if type(sp) == "table" and sp.elem == "Spec" then
                        rawSpecs[#rawSpecs + 1] = sp
                    end
                end
            elseif child.elem == "Items" then
                itemsXml = child
                for _, it in ipairs(child) do
                    if type(it) == "table" and it.elem == "Item" then
                        itemCount = itemCount + 1
                        local iid = tonumber(it.attrib and it.attrib.id)
                        if iid and iid > 0 then
                            local textParts = {}
                            for _, sub in ipairs(it) do
                                if type(sub) == "string" then
                                    textParts[#textParts + 1] = sub
                                end
                            end
                            local rawStr = table.concat(textParts, "\n")
                            itemsById[math.floor(iid)] = {
                                raw = rawStr,
                                attrib = it.attrib,
                            }
                        end
                    end
                end
            elseif child.elem == "Skills" then
                skillsXml = child
            elseif child.elem == "Notes" then
                local parts = {}
                for _, nc in ipairs(child) do
                    if type(nc) == "string" then
                        parts[#parts + 1] = nc
                    end
                end
                if #parts > 0 then
                    local rawNotes = table.concat(parts, "\n")
                    local clean = rawNotes
                        :gsub("%^x%x%x%x%x%x%x", "")
                        :gsub("%^%d", "")
                        :gsub("\r\n", "\n")
                        :gsub("\r", "\n")
                        :match("^%s*(.-)%s*$")
                    if clean and clean ~= "" then
                        notesText = truncate_utf8_bytes(clean, 32768)
                    end
                end
            end
        end
    end

    if #rawSpecs == 0 then
        return { ok = false, error = "PoB2 XML contains no <Tree><Spec> elements" }
    end
    activeIdx = math.max(1, math.min(#rawSpecs, activeIdx))
    local activeXml = rawSpecs[activeIdx]
    local activeTv = tostring((activeXml.attrib and activeXml.attrib.treeVersion) or (latestTreeVersion or "1_0"))
    if not is_bundled_tree_version(activeTv) then
        return { ok = false, error = "Unsupported PoB2 treeVersion '" .. activeTv .. "' in Target Build (bundled: 0_4, 0_5, 1_0)" }
    end

    local liveBuild = (__mainObject__ and __mainObject__.main and __mainObject__.main.modes and __mainObject__.main.modes["BUILD"]) or build
    local dataRef = (liveBuild and liveBuild.data) or data
    local stubBuild = {
        buildName = "TargetInspect",
        itemsTab = { items = {} },
        treeTab = { showConvert = false, viewer = { searchStrCached = "" } },
        data = dataRef,
    }

    local function extract_spec_xml(spXml, fallbackTitle)
        local tv = tostring((spXml.attrib and spXml.attrib.treeVersion) or (latestTreeVersion or "1_0"))
        if not is_bundled_tree_version(tv) then
            return nil, "Unsupported PoB2 treeVersion '" .. tv .. "'"
        end
        local okLoad, specOrErr = pcall(function()
            local sp = new("PassiveSpec"):PassiveSpec(stubBuild, tv)
            local loadErr = sp:Load(spXml, "TargetInspect")
            if loadErr then error("Spec load failed") end
            return sp
        end)
        if not okLoad or type(specOrErr) ~= "table" then
            return nil, "Failed to load Target Build passive spec: " .. tostring(specOrErr)
        end
        local sp = specOrErr
        local convFrom = nil
        if latestTreeVersion and sp.treeVersion ~= latestTreeVersion then
            local prevVer = tostring(sp.treeVersion)
            local okConv, convSpec = pcall(function()
                local nextSp = new("PassiveSpec"):PassiveSpec(stubBuild, latestTreeVersion)
                nextSp.title = sp.title
                nextSp:RestoreUndoState(sp:CreateUndoState(), latestTreeVersion)
                return nextSp
            end)
            if okConv and type(convSpec) == "table" then
                sp = convSpec
                convFrom = prevVer
            end
        end

        local spNodeIds = {}
        local spWs = {}
        for nid, node in pairs(sp.allocNodes or {}) do
            if type(node) == "table" and node.type ~= "ClassStart" and node.type ~= "AscendClassStart" and is_exportable_tree_node(node) then
                spNodeIds[#spNodeIds + 1] = nid
                if node.allocMode == 1 or node.allocMode == 2 then
                    spWs[tostring(nid)] = node.allocMode
                end
            end
        end
        table.sort(spNodeIds)

        local spAttr = {}
        for nid, ov in pairs(sp.hashOverrides or {}) do
            if type(ov) == "table" and ov.isAttribute and ov.dn then
                spAttr[tostring(nid)] = tostring(ov.dn)
            end
        end

        local jewelSocketItems = {}
        for _, spChild in ipairs(spXml) do
            if type(spChild) == "table" and spChild.elem == "Sockets" then
                for _, sock in ipairs(spChild) do
                    if type(sock) == "table" and sock.elem == "Socket" and type(sock.attrib) == "table" then
                        local nid = tonumber(sock.attrib.nodeId)
                        local iid = tonumber(sock.attrib.itemId)
                        if nid and iid and iid > 0 and itemsById[math.floor(iid)] then
                            jewelSocketItems[tostring(math.floor(nid))] = math.floor(iid)
                        end
                    end
                end
            end
        end

        local resClass = opt_str(sp.curClassName) or className
        local resAsc = opt_str(sp.curAscendClassName) or ""
        if resAsc == "None" then resAsc = "" end
        if resAsc == "" then resAsc = ascendClassName end
        local spTitle = opt_str(sp.title)
            or opt_str(spXml.attrib and spXml.attrib.title)
            or (resAsc ~= "" and (resAsc .. " (" .. resClass .. ")") or resClass)
        if not spTitle or spTitle == "" then
            spTitle = fallbackTitle
        end

        return {
            title = spTitle,
            treeVersion = opt_str(sp.treeVersion) or (latestTreeVersion or "1_0"),
            convertedFrom = convFrom,
            className = resClass,
            ascendClassName = resAsc,
            passiveNodeIds = spNodeIds,
            passiveWeaponSets = spWs,
            attributeOverrides = spAttr,
            jewelSocketItems = jewelSocketItems,
        }, nil
    end

    -- Select up to 12 specs (always ensuring activeIdx is included)
    local specIndicesToLoad = {}
    if #rawSpecs <= 12 then
        for i = 1, #rawSpecs do specIndicesToLoad[#specIndicesToLoad + 1] = i end
    else
        local limit = (activeIdx <= 12) and 12 or 11
        for i = 1, limit do specIndicesToLoad[#specIndicesToLoad + 1] = i end
        if activeIdx > 12 then specIndicesToLoad[#specIndicesToLoad + 1] = activeIdx end
    end

    local specsList = {}
    local activeExtracted = nil
    local resolvedActiveSpecIndex = 1
    for _, xmlIdx in ipairs(specIndicesToLoad) do
        local extracted, spErr = extract_spec_xml(rawSpecs[xmlIdx], "Tree " .. tostring(xmlIdx))
        if not extracted then
            if xmlIdx == activeIdx then
                return { ok = false, error = spErr or "Failed to load active Target Build passive spec" }
            end
        else
            local outIdx = #specsList + 1
            specsList[outIdx] = {
                index = outIdx,
                title = extracted.title,
                treeVersion = extracted.treeVersion,
                passiveNodeIds = extracted.passiveNodeIds,
                passiveWeaponSets = extracted.passiveWeaponSets,
                attributeOverrides = extracted.attributeOverrides,
                jewelSocketItems = extracted.jewelSocketItems,
            }
            if xmlIdx == activeIdx then
                activeExtracted = extracted
                resolvedActiveSpecIndex = outIdx
            end
        end
    end
    if not activeExtracted then
        return { ok = false, error = "Failed to load active Target Build passive spec" }
    end

    -- Extract ALL <Skills><SkillSet> stages (up to 12) + active skillSet
    local SKIP_DEFAULT_ATTACKS = {
        ["crossbow shot"] = true,
        ["default attack"] = true,
        ["bow shot"] = true,
        ["staff strike"] = true,
        ["mace strike"] = true,
        ["quarterstaff strike"] = true,
        ["spear stab"] = true,
        ["spear throw"] = true,
        ["sword slash"] = true,
        ["dagger stab"] = true,
        ["grenade"] = true,
        ["unarmed strike"] = true,
    }

    local function resolve_target_gem_name(gAttr)
        local rawName = opt_str(gAttr.nameSpec) or ""
        -- Preserve explicit bound Spectre / Companion names (Gems.lua templates are "Spectre: {0}" / "Companion: {0}")
        if (rawName:match("^Spectre:%s*%S") or rawName:match("^Companion:%s*%S")) and not rawName:find("{0}", 1, true) then
            return rawName
        end
        local gid = opt_str(gAttr.gemId)
        if gid and dataRef then
            local gd = lookup_gem_by_game_id({ data = dataRef }, gid)
            if gd and type(gd.name) == "string" and gd.name ~= "" and not gd.name:find("{0}", 1, true) then
                return gd.name
            end
        end
        return rawName
    end

    local function extract_skills_from_nodes(skillNodes)
        local out = {}
        local rawIdx = 0
        for _, sk in ipairs(skillNodes) do
            rawIdx = rawIdx + 1
            local sa = type(sk.attrib) == "table" and sk.attrib or {}
            local sgEnabled = (tostring(sa.enabled or "true") ~= "false")
            local gems = {}
            for _, gn in ipairs(sk) do
                if type(gn) == "table" and gn.elem == "Gem" and type(gn.attrib) == "table" then
                    local nm = resolve_target_gem_name(gn.attrib)
                    if nm ~= "" then
                        local cnt = opt_num(gn.attrib.count)
                        local gemObj = {
                            name = nm,
                            level = safe_u32(opt_num(gn.attrib.level) or 1),
                            quality = safe_u32(opt_num(gn.attrib.quality) or 0),
                            enabled = (tostring(gn.attrib.enabled or "true") ~= "false"),
                            count = (cnt and cnt >= 1) and safe_u32(cnt) or 1,
                        }
                        local sm = opt_str(gn.attrib.skillMinion) or opt_str(gn.attrib.skillMinionCalcs)
                        if sm then
                            gemObj.skillMinion = sm
                        end
                        local sms = opt_num(gn.attrib.skillMinionSkill) or opt_num(gn.attrib.skillMinionSkillCalcs)
                        if sms and sms >= 1 then
                            gemObj.skillMinionSkill = math.floor(sms)
                        end
                        gems[#gems + 1] = gemObj
                    end
                end
            end
            local isTrivialDefault = (#gems == 1 and SKIP_DEFAULT_ATTACKS[gems[1].name:lower()] == true)
            if #gems > 0 and not isTrivialDefault then
                local s1 = (tostring(sa.set1 or "true") ~= "false")
                local s2 = (tostring(sa.set2 or "true") ~= "false")
                local s3 = (tostring(sa.set3 or "false") == "true")
                local wSet = 0
                if s1 and not s2 and not s3 then wSet = 1
                elseif not s1 and s2 and not s3 then wSet = 2
                elseif not s1 and not s2 and s3 then wSet = 3 end
                out[#out + 1] = {
                    index = #out + 1,
                    label = opt_str(sa.label) or "",
                    enabled = sgEnabled,
                    isMain = (rawIdx == mainSocketGroup),
                    isBoss = false,
                    includeInFullDPS = (tostring(sa.includeInFullDPS or "false") == "true"),
                    weaponSet = wSet,
                    gems = gems,
                }
            end
        end
        return out
    end

    local skillSetsList = {}
    local activeSkillSetId = "1"
    local targetSkills = {}
    if type(skillsXml) == "table" then
        local wantedSetId = tostring((skillsXml.attrib and skillsXml.attrib.activeSkillSet) or "1")
        local rawSkillSets = {}
        local directSkillNodes = {}
        for _, sc in ipairs(skillsXml) do
            if type(sc) == "table" then
                if sc.elem == "SkillSet" then
                    rawSkillSets[#rawSkillSets + 1] = sc
                elseif sc.elem == "Skill" then
                    directSkillNodes[#directSkillNodes + 1] = sc
                end
            end
        end

        if #rawSkillSets > 0 then
            local wantedIdx = nil
            for i, ss in ipairs(rawSkillSets) do
                if tostring((ss.attrib and ss.attrib.id) or tostring(i)) == wantedSetId then
                    wantedIdx = i
                    break
                end
            end
            local ssIndices = {}
            if #rawSkillSets <= 12 then
                for i = 1, #rawSkillSets do ssIndices[#ssIndices + 1] = i end
            else
                local lim = (wantedIdx and wantedIdx > 12) and 11 or 12
                for i = 1, lim do ssIndices[#ssIndices + 1] = i end
                if wantedIdx and wantedIdx > 12 then ssIndices[#ssIndices + 1] = wantedIdx end
            end

            local matchedActive = false
            for _, i in ipairs(ssIndices) do
                local ss = rawSkillSets[i]
                local sid = opt_str(ss.attrib and ss.attrib.id) or tostring(i)
                local stitle = opt_str(ss.attrib and ss.attrib.title) or ("Skill Set " .. sid)
                local sNodes = {}
                for _, sk in ipairs(ss) do
                    if type(sk) == "table" and sk.elem == "Skill" then
                        sNodes[#sNodes + 1] = sk
                    end
                end
                local extracted = extract_skills_from_nodes(sNodes)
                skillSetsList[#skillSetsList + 1] = {
                    id = sid,
                    title = stitle,
                    skills = extracted,
                }
                if sid == wantedSetId then
                    activeSkillSetId = sid
                    targetSkills = extracted
                    matchedActive = true
                end
            end
            if not matchedActive and #skillSetsList > 0 then
                activeSkillSetId = skillSetsList[1].id
                targetSkills = skillSetsList[1].skills
            end
        elseif #directSkillNodes > 0 then
            targetSkills = extract_skills_from_nodes(directSkillNodes)
            activeSkillSetId = "1"
            skillSetsList[1] = {
                id = "1",
                title = "Default",
                skills = targetSkills,
            }
        end
    end

    -- Extract ALL <Items><ItemSet> stages (up to 12), targetItems, targetAnoint, and targetJewels
    local summaryCache = {}
    local function get_item_summary(slotName, iid)
        local key = tostring(iid) .. "|" .. tostring(slotName)
        if summaryCache[key] then return summaryCache[key] end
        local entry = itemsById[iid]
        if not entry then return nil end
        local s = summarize_target_item_raw(slotName, entry.raw, entry.attrib, dataRef)
        summaryCache[key] = s
        return s
    end

    local itemSetsList = {}
    local activeItemSetId = "1"
    local targetItems = {}
    local targetAnoint = nil
    local activeItemSetSlots = {}

    local function build_item_set(sid, title, slotElements)
        local setItems = {}
        local setAnoint = nil
        local slotListForJewels = {}
        for _, sl in ipairs(slotElements) do
            if type(sl) == "table" and sl.elem == "Slot" and type(sl.attrib) == "table" then
                local sName = opt_str(sl.attrib.name)
                local iid = tonumber(sl.attrib.itemId) or 0
                if sName and iid > 0 and itemsById[math.floor(iid)] then
                    local iidInt = math.floor(iid)
                    local summary = get_item_summary(sName, iidInt)
                    if summary then
                        if sName:match("^Jewel%s+%d+$") then
                            slotListForJewels[#slotListForJewels + 1] = { slotName = sName, summary = summary }
                        else
                            setItems[#setItems + 1] = summary
                            if sName == "Amulet" and summary.anoint then
                                setAnoint = summary.anoint
                            end
                        end
                    end
                end
            end
        end
        table.sort(setItems, function(a, b2)
            local oa = TARGET_SLOT_ORDER[a.slotName] or 999
            local ob = TARGET_SLOT_ORDER[b2.slotName] or 999
            if oa ~= ob then return oa < ob end
            return tostring(a.slotName or "") < tostring(b2.slotName or "")
        end)
        return {
            id = sid,
            title = title,
            items = setItems,
            anoint = opt_str(setAnoint),
        }, slotListForJewels
    end

    if type(itemsXml) == "table" then
        local wantedItemSetId = tostring((itemsXml.attrib and itemsXml.attrib.activeItemSet) or "1")
        local rawItemSets = {}
        local directSlots = {}
        for _, ic in ipairs(itemsXml) do
            if type(ic) == "table" then
                if ic.elem == "ItemSet" then
                    rawItemSets[#rawItemSets + 1] = ic
                elseif ic.elem == "Slot" then
                    directSlots[#directSlots + 1] = ic
                end
            end
        end

        if #rawItemSets > 0 then
            local wantedIdx = nil
            for i, iset in ipairs(rawItemSets) do
                if tostring((iset.attrib and iset.attrib.id) or tostring(i)) == wantedItemSetId then
                    wantedIdx = i
                    break
                end
            end
            local isIndices = {}
            if #rawItemSets <= 12 then
                for i = 1, #rawItemSets do isIndices[#isIndices + 1] = i end
            else
                local lim = (wantedIdx and wantedIdx > 12) and 11 or 12
                for i = 1, lim do isIndices[#isIndices + 1] = i end
                if wantedIdx and wantedIdx > 12 then isIndices[#isIndices + 1] = wantedIdx end
            end

            local matchedActive = false
            local firstSlotList = {}
            for _, i in ipairs(isIndices) do
                local iset = rawItemSets[i]
                local sid = opt_str(iset.attrib and iset.attrib.id) or tostring(i)
                local ititle = opt_str(iset.attrib and iset.attrib.title) or ("Item Set " .. sid)
                local built, slotList = build_item_set(sid, ititle, iset)
                itemSetsList[#itemSetsList + 1] = built
                if #itemSetsList == 1 then firstSlotList = slotList end
                if sid == wantedItemSetId then
                    activeItemSetId = sid
                    targetItems = built.items
                    targetAnoint = built.anoint
                    activeItemSetSlots = slotList
                    matchedActive = true
                end
            end
            if not matchedActive and #itemSetsList > 0 then
                activeItemSetId = itemSetsList[1].id
                targetItems = itemSetsList[1].items
                targetAnoint = itemSetsList[1].anoint
                activeItemSetSlots = firstSlotList
            end
        elseif #directSlots > 0 then
            local built, slotList = build_item_set("1", "Default", directSlots)
            itemSetsList[1] = built
            activeItemSetId = "1"
            targetItems = built.items
            targetAnoint = built.anoint
            activeItemSetSlots = slotList
        end
    end

    -- Resolve targetJewels map (nodeId -> PobTargetItemSummary) from active spec's <Sockets> + active ItemSet's "Jewel <nodeId>" slots
    local targetJewels = {}
    for nidStr, iid in pairs(activeExtracted.jewelSocketItems or {}) do
        local summary = get_item_summary("Jewel " .. nidStr, iid)
        if summary then
            targetJewels[nidStr] = summary
        end
    end
    for _, slEntry in ipairs(activeItemSetSlots) do
        local nidStr = type(slEntry.slotName) == "string" and slEntry.slotName:match("^Jewel%s+(%d+)$") or nil
        if nidStr and not targetJewels[nidStr] then
            targetJewels[nidStr] = slEntry.summary
        end
    end

    collectgarbage("step", 150)
    return {
        ok = true,
        level = math.floor(level),
        className = activeExtracted.className,
        ascendClassName = activeExtracted.ascendClassName,
        specTitle = activeExtracted.title,
        treeVersion = activeExtracted.treeVersion,
        convertedFromTreeVersion = activeExtracted.convertedFrom,
        passiveNodeIds = activeExtracted.passiveNodeIds,
        passiveWeaponSets = activeExtracted.passiveWeaponSets,
        attributeOverrides = activeExtracted.attributeOverrides,
        activeSpecIndex = resolvedActiveSpecIndex,
        specs = specsList,
        skills = targetSkills,
        activeSkillSetId = activeSkillSetId,
        skillSets = skillSetsList,
        activeItemSetId = activeItemSetId,
        itemSets = itemSetsList,
        targetItems = targetItems,
        targetAnoint = targetAnoint,
        targetJewels = targetJewels,
        notes = notesText,
        itemCount = itemCount,
        inspectMs = safe_u32(GetTime() - t0),
    }
end

function ARC_BRIDGE.export_pob_xml(encodeShareCode)
    local b = __mainObject__.main.modes["BUILD"]
    if not b or not b.savers then
        return { error = "Active PoB2 build state is not initialized" }
    end
    local xmlText = b:SaveDB("Omen Live")
    if not xmlText then
        return { error = "Failed to serialize PoB2 XML" }
    end
    local shareCode = nil
    if encodeShareCode then
        local comp, err = Deflate(xmlText)
        if comp then
            shareCode = common.base64.encode(comp):gsub("%+", "-"):gsub("/", "_"):gsub("[\r\n]", "")
        else
            return { error = "Deflate failed: " .. tostring(err) }
        end
    end
    return {
        xml = xmlText,
        shareCode = shareCode,
    }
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
    ["Focus"] = "Twig Focus",
    ["Quiver"] = "Broadhead Quiver",
    ["Buckler"] = "Leather Buckler",
    ["Jewel"] = "Ruby",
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
    ["Quarterstaff"] = "Staff: Warstaff",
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
    ["Shield"] = "Shield: Armour",
    ["Focus"] = "Focus",
    ["Quiver"] = "Quiver",
    ["Buckler"] = "Shield: Evasion",
    ["Jewel"] = "Jewel",
    ["Charm"] = "Charm",
    ["LifeFlask"] = "Flask: Life",
    ["ManaFlask"] = "Flask: Mana",
    ["1HWeapon"] = "One Hand Mace",
    ["2HWeapon"] = "Crossbow",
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
            elseif only == "Staff" or only == "Warstaff" then return "Quarterstaff", "weapon.warstaff"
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
        local list = b.data.itemBaseLists[listKey] or b.data.itemBaseLists[category]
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

local function mod_priority_score(text)
    local lo = text:lower()
    if PURE_RES_PRIORITY[lo] then return 125 end
    if lo:find("more spell damage") or lo:find("more spell .* damage") then return 122 end
    if lo:find("^adds # to # .* damage") then return 122 end
    if lo == "#% increased physical damage" or lo == "#% increased physical damage (local)" then return 121 end
    if lo == "# to maximum life" or lo:find("^# to maximum energy shield") then return 120 end
    if lo:find("increased movement speed") or lo:find("increased attack speed") or lo:find("increased cast speed") or lo:find("increased skill speed") then return 118 end
    if lo:find("level of all") then return 116 end
    if lo:find("increased spell damage") or lo:find("increased elemental damage") or lo:find("increased chaos damage") or lo:find("gain #% of damage as extra") or lo:find("damage with bow skills") or lo:find("additional projectile") or lo:find("additional bolt") then return 115 end
    if lo:find("critical hit chance") or lo:find("critical .*damage bonus") then return 114 end
    if lo:find("allies in your presence") or lo:find("minion") then return 112 end
    if lo:find("resistance") then return 105 end
    if lo:find("maximum life") or lo:find("energy shield") or lo:find("runic ward") then return 98 end
    if lo:find("physical damage") or lo:find("lightning damage") or lo:find("cold damage") or lo:find("fire damage") or lo:find("chaos damage") then return 94 end
    if lo:find("evasion") or lo:find("armour") or lo:find("spirit") or lo:find("deflect") or lo:find("block chance") then return 90 end
    if lo:find("accuracy") or lo:find("leech") or lo:find("strength") or lo:find("dexterity") or lo:find("intelligence") or lo:find("all attributes") then return 84 end
    if lo:find("mana") or lo:find("rarity") then return 60 end
    return 10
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
        ["Staff"] = true, ["Bow"] = true, ["Crossbow"] = true,
        ["Two Hand Axe"] = true, ["Two Hand Sword"] = true,
        ["Two Hand Mace"] = true, ["Talisman"] = true, ["Trap"] = true,
    },
}

-- PoE 2 1.0 ModItem.lua live weightVal > 0 cross-check per equipment category (v7.0.8):
-- Prevents dead legacy weight=0 mods (e.g. % increased Spell Damage on Wand/Staff/Focus, flat ES on Ring)
-- and non-natural Bloodmarked/Desecrated/GenesisTree mods from stealing Trade 2 query slots.
local function get_natural_explicit_hashes(b, category)
    ARC_BRIDGE.state.naturalModHashesCache = ARC_BRIDGE.state.naturalModHashesCache or {}
    local cached = ARC_BRIDGE.state.naturalModHashesCache[category]
    if cached then
        return cached.hashes, cached.count
    end

    local hashes = {}
    local count = 0
    local itemBases = b and b.data and b.data.itemBases
    local itemMods = b and b.data and b.data.itemMods and b.data.itemMods.Item
    if type(itemBases) ~= "table" or type(itemMods) ~= "table" then
        ARC_BRIDGE.state.naturalModHashesCache[category] = { hashes = hashes, count = 0 }
        return hashes, 0
    end

    -- Collect deduplicated natural tag sets across all non-hidden bases in this category
    local tagSets = {}
    local seenSigs = {}
    local multiMap = CATEGORY_TO_BASE_TYPES[category]
    for _, base in pairs(itemBases) do
        if type(base) == "table" and not base.hidden and type(base.tags) == "table" then
            local matches = false
            if category == "Quarterstaff" then
                matches = (base.type == "Staff" and base.subType == "Warstaff")
            elseif category == "Staff" then
                matches = (base.type == "Staff" and base.subType ~= "Warstaff")
            elseif category == "Buckler" then
                matches = (base.type == "Shield" and (base.subType == "Evasion" or base.tags.buckler == true))
            elseif multiMap then
                matches = (multiMap[base.type] == true)
            else
                matches = (base.type == category)
            end

            if matches then
                local keys = {}
                local tset = { default = true }
                for tag, enabled in pairs(base.tags) do
                    if enabled and tag ~= "default" and tag ~= "demigods" and tag ~= "not_for_sale"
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

    if #tagSets > 0 then
        for _, mod in pairs(itemMods) do
            if type(mod) == "table"
                and (mod.type == "Prefix" or mod.type == "Suffix")
                and type(mod.tradeHashes) == "table"
                and type(mod.weightKey) == "table"
                and type(mod.weightVal) == "table"
            then
                local canSpawn = false
                for _, tset in ipairs(tagSets) do
                    for i, wkey in ipairs(mod.weightKey) do
                        if tset[wkey] then
                            if (mod.weightVal[i] or 0) > 0 then
                                canSpawn = true
                            end
                            break
                        end
                    end
                    if canSpawn then break end
                end
                if canSpawn then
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
    end

    ARC_BRIDGE.state.naturalModHashesCache[category] = { hashes = hashes, count = count }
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
    local slotObj = b.itemsTab.slots[slotName]
    if not slotObj then
        return { error = "Unknown slot: " .. tostring(slotName) }
    end
    -- Gate #3 M2: Block inactive/hidden conditional slots (e.g. Ring 3 without Unseen Hand) BEFORE hitting Trade 2!
    if slotObj.inactive then
        return { error = "Slot '" .. slotName .. "' is inactive for this build" }
    end
    if not slotObj.weaponSet and type(slotObj.shown) == "function" then
        local okShown, shown = pcall(slotObj.shown)
        if okShown and not shown then
            return { error = "Slot '" .. slotName .. "' is not unlocked for this build" }
        end
    end

    local curItem = slotObj.selItemId and b.itemsTab.items[slotObj.selItemId]
    local tradeHelpers = get_trade_helpers()
    local tradeApiCat, inferredCat = tradeHelpers.getTradeCategory(slotName, curItem)

    -- Honor caller's explicit itemCategory override; for empty Weapon 1/2 infer class/skill/offhand archetype cleanly!
    local category = opt_str(req.itemCategory) or inferredCat
    local baseSlotForCat = slotName:gsub(" Swap$", ""):gsub(" Set 3$", "")
    if baseSlotForCat == "Weapon 1" and curItem == nil and opt_str(req.itemCategory) == nil then
        category, tradeApiCat = infer_default_weapon1_category(b)
    elseif baseSlotForCat == "Weapon 2" and curItem == nil and opt_str(req.itemCategory) == nil then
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

    local baseName = resolve_blank_base(b, category, (opt_str(req.itemCategory) == nil) and curItem or nil)
    if not baseName then
        return { error = "No valid PoE 2 base item found for category '" .. tostring(category) .. "'" }
    end

    local blankRaw = "Rarity: RARE\nOmen Probe\n" .. baseName .. "\n"
    local blankItem = new("Item"):Item(blankRaw)
    if not blankItem or not blankItem.base then
        return { error = "Failed to construct probe base item '" .. tostring(baseName) .. "'" }
    end
    -- Re-derive tradeApiCat from blankItem when caller explicitly overrode itemCategory (L2)
    if opt_str(req.itemCategory) then
        local overrideApiCat = tradeHelpers.getTradeCategory(slotName, blankItem)
        if overrideApiCat then tradeApiCat = overrideApiCat end
    end

    -- Verify the probe item is actually equippable in this slot (e.g., Shield on Weapon 2 fails if 2H Crossbow is in Weapon 1!)
    if not b.itemsTab:IsItemValidForSlot(blankItem, slotName) then
        return { error = "Slot '" .. slotName .. "' is blocked by currently equipped Weapon 1" }
    end

    local baseOut = ARC_BRIDGE.state.calcFunc({ repSlotName = slotName, repItem = blankItem }, false)
    local baseM = extract_output_metrics(baseOut, false)
    local equippedM = extract_output_metrics(ARC_BRIDGE.state.calcBase)

    local wDps, wEhp, wMaxHit = 1.0, 0.85, 0.55
    if mode == "dps" or mode == "max_dps" then
        wDps, wEhp, wMaxHit = 1.8, 0.25, 0.15
    elseif mode == "survival" or mode == "ehp" then
        wDps, wEhp, wMaxHit = 0.25, 1.5, 1.2
    end

    local qMods = load_query_mods()
    local explicitTable = qMods and qMods["Explicit"] or {}
    -- v7.0.8: Cross-check explicit QueryMods against live Data/ModItem.lua natural weightVal > 0 rolls
    -- so dead 1.0 mods (weight=0) and non-natural Bloodmarked/GenesisTree/Essence traps never hijack slots.
    local activeNatural, activeNaturalCount = get_natural_explicit_hashes(b, category)
    local useNaturalFilter = (activeNaturalCount >= 5)
    local candidates = {}
    for hashKey, entry in pairs(explicitTable) do
        local range = entry[category]
        if range and entry.tradeMod and entry.tradeMod.id and entry.tradeMod.text then
            local hashStr = tostring(hashKey)
            local allowed = (not useNaturalFilter) or (activeNatural[hashStr] == true)
            if allowed then
                local _, hashCount = entry.tradeMod.text:gsub("#", "")
                if (hashCount == 1 or hashCount == 2) and range.max ~= nil and range.min ~= nil and (range.max ~= 0 or range.min ~= 0) then
                    local effRange = range
                    -- PoE 2 1.0: Natural Focus +Spell Skills caps at +1 (GlobalSpellGemsLevelFociPrefix1, ilvl 33); +2 is Essence-only ilvl 72+.
                    if category == "Focus" and hashStr == "124131830" and effRange.max > 1 then
                        effRange = { min = math.min(effRange.min, 1), max = 1 }
                    end
                    candidates[#candidates + 1] = { entry = entry, range = effRange }
                end
            end
        end
    end

    table.sort(candidates, function(a, b2)
        local pa, pb = mod_priority_score(a.entry.tradeMod.text), mod_priority_score(b2.entry.tradeMod.text)
        if pa ~= pb then return pa > pb end
        return a.entry.tradeMod.id < b2.entry.tradeMod.id
    end)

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
                    return ARC_BRIDGE.state.calcFunc({ repSlotName = slotName, repItem = testItem }, false)
                end)
                if okCalc and out then
                    local m = extract_output_metrics(out, false)
                    local dpsPct = compute_pct_delta(baseM.combinedDps, m.combinedDps)
                    local ehpPct = compute_pct_delta(baseM.totalEhp, m.totalEhp)
                    local maxPct = compute_pct_delta(baseM.worstMaxHit, m.worstMaxHit)
                    local gain = (dpsPct * wDps) + (ehpPct * wEhp) + (maxPct * wMaxHit)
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
                        }
                    end
                end
            end
        end
    end

    table.sort(results, function(a, b2) return a.totalGainPct > b2.totalGainPct end)

    local curDpsLoss = compute_pct_delta(equippedM.combinedDps, baseM.combinedDps)
    local curEhpLoss = compute_pct_delta(equippedM.totalEhp, baseM.totalEhp)
    -- Symmetric denominator (% gain of currently equipped item over blank base) for fair Slot Priority headroom (C1!)
    local eqOverBlankDps = compute_pct_delta(baseM.combinedDps, equippedM.combinedDps)
    local eqOverBlankEhp = compute_pct_delta(baseM.totalEhp, equippedM.totalEhp)
    local eqOverBlankMax = compute_pct_delta(baseM.worstMaxHit, equippedM.worstMaxHit)

    collectgarbage("step", 200)
    return {
        slotName = slotName,
        itemCategory = category,
        tradeApiCategory = tradeApiCat or "",
        mode = mode,
        testedMods = tested,
        equippedName = curItem and (curItem.name or curItem.title or curItem.baseName) or "(Empty)",
        blankDeltaDpsPct = curDpsLoss,
        blankDeltaEhpPct = curEhpLoss,
        equippedOverBlankDpsPct = eqOverBlankDps,
        equippedOverBlankEhpPct = eqOverBlankEhp,
        equippedOverBlankMaxHitPct = eqOverBlankMax,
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
    local maxLevel = opt_num(req.maxLevel) or (b.characterLevel or 100)
    local limit = opt_num(req.limit) or 25
    local udb = __mainObject__.main.uniqueDB
    if not udb or not udb.list then
        return { error = "PoB2 uniqueDB not loaded" }
    end

    local baseM = extract_output_metrics(ARC_BRIDGE.state.calcBase)
    local bossBaseDps = ARC_BRIDGE.state.bossBaseEval and ARC_BRIDGE.state.bossBaseEval.dps or nil
    local bossIdx = ARC_BRIDGE.state.bossSkillIndex
    local curWep = b.itemsTab.slots["Weapon 1"] and b.itemsTab.slots["Weapon 1"].selItemId
        and b.itemsTab.items[b.itemsTab.slots["Weapon 1"].selItemId]

    -- Precompute currently equipped unique titles for limit == 1 enforcement across ring slots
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
                        local keep = true
                        -- For Weapon 1, match equipped weapon type & Staff/Warstaff subtype
                        if candSlots[1] == "Weapon 1" and curWep and curWep.base then
                            if item.type ~= curWep.type then
                                keep = false
                            elseif item.type == "Staff" and (item.base.subType or "") ~= (curWep.base.subType or "") then
                                keep = false
                            end
                        end
                        if keep then
                            uniqueList[#uniqueList + 1] = { name = name, item = item, slots = candSlots, reqLvl = reqLvl }
                        end
                    end
                end
            end
        end
    end
    table.sort(uniqueList, function(a, b2) return a.name < b2.name end)

    local ranked = {}
    for _, u in ipairs(uniqueList) do
        local bestScore, bestEntry = -1e9, nil
        for _, sName in ipairs(u.slots) do
            local title = u.item.title or u.name
            local alreadyInThisSlot = (equippedTitlesBySlot[sName] == title)
            local limitBlocked = (u.item.limit == 1) and (equippedTitlesAll[title] ~= nil) and (not alreadyInThisSlot)
            if not alreadyInThisSlot and not limitBlocked then
                local okCalc, newOut = pcall(function()
                    return ARC_BRIDGE.state.calcFunc({ repSlotName = sName, repItem = u.item }, false)
                end)
                if okCalc and newOut then
                    local nm = extract_output_metrics(newOut, false)
                    local dpsPct = compute_pct_delta(baseM.combinedDps, nm.combinedDps)
                    local ehpPct = compute_pct_delta(baseM.totalEhp, nm.totalEhp)
                    local worstPct = compute_pct_delta(baseM.worstMaxHit, nm.worstMaxHit)
                    local bossPct = nil
                    if bossBaseDps and bossIdx then
                        local bossRepSlot, shouldEvalBoss = resolve_boss_rep_slot(b, sName, bossIdx)
                        if shouldEvalBoss and bossRepSlot then
                            local bEval = eval_boss_skill(b, { repSlotName = bossRepSlot, repItem = u.item })
                            if bEval then
                                bossPct = compute_pct_delta(bossBaseDps, bEval.dps)
                            end
                        end
                    end
                    local uType = u.item.type or (u.item.base and u.item.base.type) or ""
                    local verdict, score = grade_delta(dpsPct, bossPct, ehpPct, worstPct, sName, {
                        isDefensiveOffhand = (uType == "Shield" or uType == "Buckler" or uType == "Focus" or uType == "Sceptre"),
                        isBoots = (sName == "Boots"),
                        moveSpeedDeltaPct = round_n(nm.moveSpeedPct - baseM.moveSpeedPct, 1),
                    })
                    if score > bestScore then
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
                            moveSpeedDeltaPct = round_n(nm.moveSpeedPct - baseM.moveSpeedPct, 1),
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

    local baseM = extract_output_metrics(ARC_BRIDGE.state.calcBase)
    local bossBaseDps = ARC_BRIDGE.state.bossBaseEval and ARC_BRIDGE.state.bossBaseEval.dps or nil
    local bossIdx = ARC_BRIDGE.state.bossSkillIndex

    local socketableSlots = slotFilter and { slotFilter } or {
        "Weapon 1", "Weapon 2", "Helmet", "Body Armour", "Gloves", "Boots"
    }

    local allRecs = {}
    local evaluated = 0

    for _, sName in ipairs(socketableSlots) do
        local slotObj = b.itemsTab.slots[sName]
        local eqItem = slotObj and slotObj.selItemId and b.itemsTab.items[slotObj.selItemId]
        if eqItem and eqItem.base and eqItem.raw then
            local maxNat = max_natural_sockets(b, eqItem)
            local eqSockets = safe_u32(eqItem.itemSocketCount)
            if maxNat > 0 and not eqItem.mirrored and (eqSockets > 0 or (not eqItem.corrupted and not eqItem.sanctified)) then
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
                                            local nm = extract_output_metrics(out, false)
                                            local dPct = compute_pct_delta(baseM.combinedDps, nm.combinedDps)
                                            local ePct = compute_pct_delta(baseM.totalEhp, nm.totalEhp)
                                            local wDelta = nm.worstMaxHit - baseM.worstMaxHit
                                            local wPct = compute_pct_delta(baseM.worstMaxHit, nm.worstMaxHit)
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
                        table.sort(slotBest, function(a, b2) return a.compositeScore > b2.compositeScore end)
                        local seenBestRune = {}
                        local taken = 0
                        for _, rec in ipairs(slotBest) do
                            if not seenBestRune[rec.runeName] then
                                seenBestRune[rec.runeName] = true
                                taken = taken + 1
                                if bossBaseDps and bossIdx then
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

    local baseM = extract_output_metrics(ARC_BRIDGE.state.calcBase, ARC_BRIDGE.state.mainEnv)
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
    if amuItem and type(amuItem.enchantModLines) == "table" then
        for _, ml in ipairs(amuItem.enchantModLines) do
            if ml and type(ml.line) == "string" then
                local allocName = ml.line:match("^Allocates (.+)$")
                if allocName then
                    for nid, node in pairs(b.spec.nodes or {}) do
                        if type(node) == "table" and node.dn == allocName and granted[nid] and not b.spec.allocNodes[nid] then
                            removeCurrentAnoint = removeCurrentAnoint or {}
                            removeCurrentAnoint[nid] = true
                            break
                        end
                    end
                end
            end
        end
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
            local nm = extract_output_metrics(out, false)
            local dPct = compute_pct_delta(baseM.combinedDps, nm.combinedDps)
            local ePct = compute_pct_delta(baseM.totalEhp, nm.totalEhp)
            local wDelta = nm.worstMaxHit - baseM.worstMaxHit
            local wPct = compute_pct_delta(baseM.worstMaxHit, nm.worstMaxHit)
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
        if bossBaseDps and bossIdx and rec._node then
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
    local baseM = extract_output_metrics(ARC_BRIDGE.state.calcBase)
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
                        if ascOk and specNode.type ~= "ClassStart" and specNode.type ~= "AscendClassStart" then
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
            local nm = extract_output_metrics(out, false)
            local dPct = compute_pct_delta(baseM.combinedDps, nm.combinedDps)
            local ePct = compute_pct_delta(baseM.totalEhp, nm.totalEhp)
            local wDelta = nm.worstMaxHit - baseM.worstMaxHit
            local wPct = compute_pct_delta(baseM.worstMaxHit, nm.worstMaxHit)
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
        for nid, node in pairs(allocNodes) do
            if not granted[nid] then
                allocIds[#allocIds + 1] = nid
                if node.type == "ClassStart" or node.type == "AscendClassStart" then
                    startIds[#startIds + 1] = nid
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
                            if lnid and lnid ~= skipId and allocNodes[lnid] and not seen[lnid] then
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
                    local nm = extract_output_metrics(outR, false)
                    local dPct = compute_pct_delta(baseM.combinedDps, nm.combinedDps)
                    local ePct = compute_pct_delta(baseM.totalEhp, nm.totalEhp)
                    local wPct = compute_pct_delta(baseM.worstMaxHit, nm.worstMaxHit)
                    -- Loss is positive when removing hurts DPS/eHP; <= 0 means free/beneficial refund!
                    local loss = -((dPct * wDps) + (ePct * wEhp) + (wPct * wMaxHit))
                    local pts = math.max(1, #rw.removed)
                    refundCandidates[#refundCandidates + 1] = {
                        nodeId = safe_u32(rw.nid),
                        stringId = tostring(rw.node.stringId or ""),
                        name = rw.node.dn or ("Node " .. tostring(rw.nid)),
                        nodeType = tostring(rw.node.type or "Normal"),
                        pointsFreed = safe_u32(pts),
                        clearDpsPct = dPct,
                        ehpPct = ePct,
                        compositeLoss = round_n(loss, 2),
                        lossPerPoint = round_n(loss / pts, 2),
                        removedNodeIds = remOut,
                    }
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

local GGG_INV_SLOT_MAP = {
    ["Weapon"] = "Weapon 1",
    ["Offhand"] = "Weapon 2",
    ["Weapon2"] = "Weapon 1 Swap",
    ["Offhand2"] = "Weapon 2 Swap",
    ["Weapon3"] = "Weapon 1 Set 3",
    ["Offhand3"] = "Weapon 2 Set 3",
    ["Helm"] = "Helmet",
    ["BodyArmour"] = "Body Armour",
    ["Gloves"] = "Gloves",
    ["Boots"] = "Boots",
    ["Amulet"] = "Amulet",
    ["Ring"] = "Ring 1",
    ["Ring2"] = "Ring 2",
    ["Ring3"] = "Ring 3",
    ["Belt"] = "Belt",
    ["IncursionArmLeft"] = "Arm 2",
    ["IncursionArmRight"] = "Arm 1",
    ["IncursionLegLeft"] = "Leg 2",
    ["IncursionLegRight"] = "Leg 1",
    ["AssassinCoin1"] = "Prospero's Coin 1",
    ["AssassinCoin2"] = "Prospero's Coin 2",
}

local function extract_equipped_gear_icons(charData, b)
    local icons = {}
    if type(charData) ~= "table" then return icons end
    local function scan_list(list)
        if type(list) ~= "table" then return end
        for _, it in ipairs(list) do
            if type(it) == "table" and type(it.icon) == "string" and it.icon:match("^https://") then
                local inv = it.inventoryId
                local sName = nil
                if inv == "Flask" and type(it.x) == "number" then
                    if it.x > 1 then
                        sName = "Charm " .. tostring(math.floor(it.x) - 1)
                    else
                        sName = "Flask " .. tostring(math.floor(it.x) + 1)
                    end
                elseif inv == "PassiveJewels" and type(it.x) == "number" then
                    local jSlots = b and b.latestTree and b.latestTree.jewelSlots
                    local jNodeId = jSlots and jSlots[math.floor(it.x) + 1]
                    if jNodeId then
                        sName = "Jewel " .. tostring(jNodeId)
                    end
                elseif type(inv) == "string" then
                    sName = GGG_INV_SLOT_MAP[inv]
                end
                if sName then
                    icons[sName] = it.icon
                end
            end
        end
    end
    scan_list(charData.equipment)
    scan_list(charData.jewels)
    return icons
end

-- v6.0 Deliverable 6: Import official PoE 2 character JSON directly via PoB2's bundled ImportTab
-- Accepts either `{"character": {...}}` (GGG OAuth `/character/{realm}/{name}` response) or direct character table/JSON.
function ARC_BRIDGE.import_character_json(jsonStr)
    local t0 = GetTime()
    local decoded = nil
    if type(jsonStr) == "string" then
        local trimmed = jsonStr:match("^%s*(.-)%s*$") or ""
        if trimmed == "" then
            return { ok = false, error = "Empty character JSON" }
        end
        local okReq, dkjson = pcall(require, "dkjson")
        if not okReq or not dkjson or type(dkjson.decode) ~= "function" then
            return { ok = false, error = "PoB2 dkjson decoder unavailable" }
        end
        local obj, _, errDec = dkjson.decode(trimmed)
        if not obj or type(obj) ~= "table" then
            return { ok = false, error = "Invalid character JSON: " .. tostring(errDec or "decode failed") }
        end
        decoded = obj
    elseif type(jsonStr) == "table" then
        decoded = jsonStr
    else
        return { ok = false, error = "Expected JSON string or character table" }
    end

    if type(decoded) ~= "table" then
        return { ok = false, error = "Invalid character payload: expected JSON object" }
    end
    if decoded.error ~= nil then
        local errMsg = "Character API returned an error"
        if type(decoded.error) == "table" then
            local code = decoded.error.code
            local msg = decoded.error.message or decoded.error.error_description
            if msg and code then
                errMsg = string.format("Character API error (%s): %s", tostring(code), tostring(msg))
            elseif msg then
                errMsg = "Character API error: " .. tostring(msg)
            elseif code then
                errMsg = "Character API error code " .. tostring(code)
            end
        elseif type(decoded.error) == "string" and decoded.error ~= "" then
            errMsg = "Character API error: " .. decoded.error
        end
        return { ok = false, error = errMsg }
    end
    if decoded.character ~= nil and type(decoded.character) ~= "table" then
        return { ok = false, error = "Invalid character payload: 'character' field must be an object" }
    end

    local charData = (decoded.character ~= nil) and decoded.character or decoded
    if type(charData) ~= "table" then
        return { ok = false, error = "Character payload missing object data" }
    end

    local hasClass = type(charData.class) == "string" and charData.class:match("%S") ~= nil
    local hasEquipment = type(charData.equipment) == "table"
    local hasPassives = type(charData.passives) == "table"
    local hasSkills = type(charData.skills) == "table"
    if not (hasClass or hasEquipment or hasPassives or hasSkills) then
        return { ok = false, error = "Invalid character payload: missing class, equipment, passives, and skills" }
    end

    -- Normalize optional subtables so PoB2 ImportTab never nil-indexes on partial payloads
    charData.name = opt_str(charData.name) or "Imported Character"
    charData.class = opt_str(charData.class)
    charData.league = opt_str(charData.league) or ""
    charData.level = math.max(1, math.min(100, math.floor(opt_num(charData.level) or 1)))
    charData.equipment = type(charData.equipment) == "table" and charData.equipment or {}
    charData.jewels = type(charData.jewels) == "table" and charData.jewels or {}
    charData.skills = type(charData.skills) == "table" and charData.skills or {}
    charData.passives = type(charData.passives) == "table" and charData.passives or {}
    charData.passives.hashes = type(charData.passives.hashes) == "table" and charData.passives.hashes or {}
    charData.passives.specialisations = type(charData.passives.specialisations) == "table" and charData.passives.specialisations or {}
    charData.passives.skill_overrides = type(charData.passives.skill_overrides) == "table" and charData.passives.skill_overrides or {}
    charData.passives.jewel_data = type(charData.passives.jewel_data) == "table" and charData.passives.jewel_data or {}
    charData.passives.quest_stats = type(charData.passives.quest_stats) == "table" and charData.passives.quest_stats or {}

    local numericDefenceProps = {
        ["Energy Shield"] = true,
        ["Runic Ward"] = true,
        ["Armour"] = true,
        ["Evasion Rating"] = true,
    }

    local function sanitize_value_tuples(vals, requireNumeric)
        local cleaned = {}
        if type(vals) ~= "table" then return cleaned end
        for _, v in ipairs(vals) do
            if type(v) == "table" then
                local first = v[1]
                if type(first) == "number" then
                    first = tostring(first)
                end
                if type(first) == "string" then
                    if not requireNumeric or tonumber(first) ~= nil then
                        cleaned[#cleaned + 1] = { first, v[2] or 0 }
                    end
                end
            end
        end
        return cleaned
    end

    local function sanitize_item_properties(props)
        local cleaned = {}
        if type(props) ~= "table" then return cleaned end
        for _, p in pairs(props) do
            if type(p) == "table" and type(p.name) == "string" then
                local pNameClean = p.name:gsub("%[.-|([^%]]+)%]", "%1"):gsub("[%[%]|]", "")
                local needNum = numericDefenceProps[p.name] == true or numericDefenceProps[pNameClean] == true
                local vals = sanitize_value_tuples(p.values, needNum)
                if #vals > 0 then
                    p.values = vals
                    cleaned[#cleaned + 1] = p
                end
            end
        end
        return cleaned
    end

    local function sanitize_item_requirements(reqs)
        local cleaned = {}
        if type(reqs) ~= "table" then return nil end
        for _, r in ipairs(reqs) do
            if type(r) == "table" and type(r.name) == "string" then
                local vals = sanitize_value_tuples(r.values, false)
                if #vals > 0 then
                    r.values = vals
                    cleaned[#cleaned + 1] = r
                end
            end
        end
        return cleaned
    end

    -- Preserve sequential indices on skill properties because ImportTab.lua:1194,1199
    -- reads skillData.properties[_ + 1].values[1][1] and [_ + 2].values[1][1] directly!
    local function sanitize_skill_properties(props)
        local cleaned = {}
        if type(props) ~= "table" then return cleaned end
        local maxIdx = 0
        for k in pairs(props) do
            if type(k) == "number" and k > maxIdx then maxIdx = k end
        end
        for i = 1, maxIdx do
            local p = props[i]
            if type(p) == "table" then
                local pName = type(p.name) == "string" and p.name or ""
                local vals = sanitize_value_tuples(p.values, false)
                if #vals == 0 then
                    if pName == "Level" or pName:find("Quality", 1, true) then
                        pName = ""
                    end
                    vals = { { "", 0 } }
                end
                p.name = pName
                p.values = vals
                cleaned[i] = p
            else
                cleaned[i] = { name = "", values = { { "", 0 } } }
            end
        end
        return cleaned
    end

    local function normalize_item_entry(it, fallbackId)
        if type(it) ~= "table" then return end
        -- Guard PoB2 ImportTab.lua:1702 (`item.uniqueID == itemData.id` evaluates `nil == nil` as true
        -- and overwrites previous equipped items when partial GGG JSON omits `id`!).
        if (type(it.id) ~= "string" or it.id == "") and fallbackId then
            it.id = fallbackId
        end
        if type(it.name) ~= "string" then it.name = "" end
        if type(it.typeLine) ~= "string" then it.typeLine = "" end
        it.ilvl = opt_num(it.ilvl) or 0
        if it.properties ~= nil then
            it.properties = sanitize_item_properties(it.properties)
        end
        if it.requirements ~= nil then
            it.requirements = sanitize_item_requirements(it.requirements)
        end
        if type(it.socketedItems) == "table" then
            for sIdx, sock in pairs(it.socketedItems) do
                normalize_item_entry(sock, fallbackId and (fallbackId .. "_s" .. tostring(sIdx)) or nil)
            end
        end
    end

    local function normalize_skill_entry(sk)
        if type(sk) ~= "table" then return end
        if type(sk.typeLine) ~= "string" then sk.typeLine = "" end
        sk.properties = sanitize_skill_properties(sk.properties)
        if type(sk.socketedItems) == "table" then
            for _, sup in pairs(sk.socketedItems) do
                normalize_skill_entry(sup)
            end
        end
    end

    for idx, it in ipairs(charData.equipment) do normalize_item_entry(it, "omen_eq_" .. tostring(idx)) end
    for idx, it in ipairs(charData.jewels) do normalize_item_entry(it, "omen_jw_" .. tostring(idx)) end
    for _, sk in pairs(charData.skills) do normalize_skill_entry(sk) end

    if GlobalCache and GlobalCache.cachedData then
        wipeGlobalCache()
    end
    __mainObject__.promptMsg = nil
    if __mainObject__.main and __mainObject__.main.popups then
        wipeTable(__mainObject__.main.popups)
    end

    arc_new_build()
    local b = __mainObject__.main.modes["BUILD"]
    build = b
    if not b or not b.importTab then
        return { ok = false, error = "PoB2 ImportTab is unavailable in headless mode" }
    end

    if b.importTab.controls then
        if b.importTab.controls.charImportTreeClearJewels then b.importTab.controls.charImportTreeClearJewels.state = true end
        if b.importTab.controls.charImportItemsClearItems then b.importTab.controls.charImportItemsClearItems.state = true end
        if b.importTab.controls.charImportItemsClearSkills then b.importTab.controls.charImportItemsClearSkills.state = true end
    end

    -- Normalize non-colliding isSwitchable alt node IDs in character JSON hashes/specialisations
    local latestTreeForAlt = (__mainObject__ and __mainObject__.main and __mainObject__.main.tree and latestTreeVersion and __mainObject__.main.tree[latestTreeVersion]) or (b and b.spec and b.spec.tree)
    -- If class was omitted on a partial payload, infer a valid PoE 2 tree class instead of hardcoding Mercenary
    if not charData.class then
        local inferredClass = nil
        if latestTreeForAlt and type(latestTreeForAlt.nodes) == "table" then
            for _, h in ipairs(charData.passives.hashes) do
                local nd = latestTreeForAlt.nodes[tonumber(h)]
                if nd and nd.ascendancyName and nd.ascendancyName ~= "" then
                    inferredClass = nd.ascendancyName
                    break
                end
            end
        end
        if not inferredClass and latestTreeForAlt and type(latestTreeForAlt.classes) == "table" then
            local curId = (b and b.spec and b.spec.curClassId)
            if curId and latestTreeForAlt.classes[curId] and latestTreeForAlt.classes[curId].name then
                inferredClass = latestTreeForAlt.classes[curId].name
            else
                for _, cls in pairs(latestTreeForAlt.classes) do
                    if type(cls) == "table" and type(cls.name) == "string" and cls.name ~= "" then
                        inferredClass = cls.name
                        break
                    end
                end
            end
        end
        charData.class = inferredClass or (b and b.spec and opt_str(b.spec.curClassName)) or ""
    end
    local altMapChar = get_switchable_alt_id_map(latestTreeForAlt)
    if next(altMapChar) then
        for i, h in ipairs(charData.passives.hashes) do
            local hn = tonumber(h)
            if hn and altMapChar[hn] then
                charData.passives.hashes[i] = altMapChar[hn]
            end
        end
        for _, setNodes in pairs(charData.passives.specialisations) do
            if type(setNodes) == "table" then
                for i, h in ipairs(setNodes) do
                    local hn = tonumber(h)
                    if hn and altMapChar[hn] then
                        setNodes[i] = altMapChar[hn]
                    end
                end
            end
        end
    end

    local okImp, errImp = pcall(function()
        b.importTab:ImportPassiveTreeAndJewels(charData)
        b.importTab:ImportItemsAndSkills(charData)
    end)

    __mainObject__.promptMsg = nil
    if __mainObject__.main and __mainObject__.main.popups then
        wipeTable(__mainObject__.main.popups)
    end

    if not okImp then
        arc_new_build()
        ARC_BRIDGE.state.calcFunc = nil
        ARC_BRIDGE.state.calcBase = nil
        ARC_BRIDGE.state.mainEnv = nil
        ARC_BRIDGE.state.bossCalcBase = nil
        ARC_BRIDGE.state.bossProfile = nil
        ARC_BRIDGE.state.bossEvalContext = nil
        ARC_BRIDGE.state.bossBaseEval = nil
        return { ok = false, error = "PoB2 character JSON import failed: " .. tostring(errImp) }
    end

    -- Warm one frame so gem grantedEffect/skillTypes are resolved for auto-skill & enemyDistance detection
    b.buildFlag = true
    runCallback("OnFrame")

    -- Auto-detect clear and boss skill indices cleanly across all PoE 2 classes & builds:
    -- Respect explicit Rapid Shot / Shockburst Shards if present; otherwise auto-pick highest-DPS
    -- enabled non-buff/non-curse active skill group!
    local IMPORT_DEFAULT_ATTACKS = {
        ["crossbow shot"] = true,
        ["default attack"] = true,
        ["bow shot"] = true,
        ["staff strike"] = true,
        ["mace strike"] = true,
        ["quarterstaff strike"] = true,
        ["spear stab"] = true,
        ["spear throw"] = true,
        ["sword slash"] = true,
        ["dagger stab"] = true,
        ["grenade"] = true,
        ["unarmed strike"] = true,
    }

    local function find_first_active_gem_effect(sg)
        if not sg or type(sg.gemList) ~= "table" then return nil, nil end
        local skillsTbl = (b.data and b.data.skills) or {}
        for _, g in ipairs(sg.gemList) do
            if g.enabled ~= false then
                local ge = (g.gemData and g.gemData.grantedEffect)
                    or (g.skillId and skillsTbl[g.skillId])
                    or nil
                if ge and not ge.support then
                    return g, ge
                end
            end
        end
        return nil, nil
    end

    local explicitClearIdx = nil
    local bossIdx = nil
    local dpsCandidates = {}
    for idx, sg in ipairs(b.skillsTab.socketGroupList or {}) do
        if sg.enabled ~= false and type(sg.gemList) == "table" and #sg.gemList > 0 then
            local nm1 = (sg.gemList[1].nameSpec or ""):lower()
            if nm1 == "rapid shot" and not explicitClearIdx then
                explicitClearIdx = idx
            elseif (nm1 == "shockburst shards" or (sg.gemList[1].skillId == "ShockburstShardsPlayer")) and not bossIdx then
                bossIdx = idx
            end

            local actGem, ge = find_first_active_gem_effect(sg)
            if actGem and ge then
                local actNm = (actGem.nameSpec or ge.name or ""):lower()
                local isTrivialDefault = (sg.source == "Default Attack")
                    or (#sg.gemList == 1 and IMPORT_DEFAULT_ATTACKS[actNm] == true)
                local st = ge.skillTypes or {}
                local isCurseOrUtility = (
                    st[SkillType.AppliesCurse] == true
                    or st[SkillType.Hex] == true
                    or st[SkillType.Mark] == true
                    or st[SkillType.Warcry] == true
                    or st[SkillType.Guard] == true
                    or st[SkillType.Aura] == true
                    or st[SkillType.Banner] == true
                    or st[SkillType.Herald] == true
                    or st[SkillType.Blink] == true
                )
                local isPureBuff = (
                    (st[SkillType.Buff] == true or st[SkillType.Persistent] == true or st[SkillType.HasReservation] == true)
                    and not (
                        st[SkillType.Minion] == true
                        or st[SkillType.CreatesMinion] == true
                        or st[SkillType.SummonsTotem] == true
                        or st[SkillType.Damage] == true
                        or st[SkillType.Attack] == true
                    )
                )
                if not isTrivialDefault and not isCurseOrUtility and not isPureBuff then
                    dpsCandidates[#dpsCandidates + 1] = {
                        idx = idx,
                        isSocketed = (not sg.source and not sg.sourceItem and not sg.sourceNode),
                        gemCount = #sg.gemList,
                    }
                end
            end
        end
    end

    local clearIdx = explicitClearIdx or b.mainSocketGroup or 1
    if not explicitClearIdx and #dpsCandidates > 0 and b.calcsTab and b.calcsTab.calcs then
        local bestIdx = dpsCandidates[1].idx
        local bestDps = -1
        local bestSocketed = false
        local evalLimit = math.min(#dpsCandidates, 12)
        for ci = 1, evalLimit do
            local cand = dpsCandidates[ci]
            b.mainSocketGroup = cand.idx
            local okE, envE = pcall(function()
                local e = b.calcsTab.calcs.initEnv(b, "CALCULATOR")
                b.calcsTab.calcs.perform(e)
                return e
            end)
            local dpsVal = 0
            if okE and envE and envE.player and envE.player.output then
                local mE = extract_output_metrics(envE.player.output, envE)
                dpsVal = effective_primary_dps(mE, false)
            end
            if dpsVal > bestDps + 0.01 or (math.abs(dpsVal - bestDps) <= 0.01 and cand.isSocketed and not bestSocketed) then
                bestDps = dpsVal
                bestIdx = cand.idx
                bestSocketed = cand.isSocketed
            end
        end
        clearIdx = bestIdx
    end

    if bossIdx == clearIdx then bossIdx = nil end
    ARC_BRIDGE.state.clearSkillIndex = clearIdx
    ARC_BRIDGE.state.bossSkillIndex = bossIdx
    b.mainSocketGroup = clearIdx

    -- Infer default enemyDistance from main clear skill's SkillType:
    -- 10 (1.0m) for pure Melee skills; 40 (4.0m) for ranged/projectile/spell builds.
    local defaultEnemyDistance = 40
    local clearSg = b.skillsTab.socketGroupList and b.skillsTab.socketGroupList[clearIdx]
    local _, clearGe = find_first_active_gem_effect(clearSg)
    if clearGe and type(clearGe.skillTypes) == "table" then
        local st = clearGe.skillTypes
        if st[SkillType.Melee] == true
            and st[SkillType.Projectile] ~= true
            and st[SkillType.RangedAttack] ~= true
            and st[SkillType.Spell] ~= true then
            defaultEnemyDistance = 10
        end
    end

    if b.configTab then
        local activeSet = b.configTab.configSets and b.configTab.configSets[b.configTab.activeConfigSetId]
        local inp = (activeSet and activeSet.input) or b.configTab.input
        if inp then
            inp["enemyDistance"] = defaultEnemyDistance
            if b.configTab.input and b.configTab.input ~= inp then
                b.configTab.input["enemyDistance"] = defaultEnemyDistance
            end
        end
        if b.configTab.UpdateControls then
            pcall(function() b.configTab:UpdateControls() end)
        end
        if b.configTab.BuildModList then
            b.configTab:BuildModList()
        end
    end

    refresh_warm_calculators()

    local allocatedNodeIds = {}
    local allocatedAscIds = {}
    local questRewardNodeIds = {}
    local passiveWeaponSets = {}
    for nid, node in pairs(b.spec.allocNodes or {}) do
        if type(node) == "table" and node.type ~= "ClassStart" and node.type ~= "AscendClassStart" then
            if is_exportable_tree_node(node) then
                if node.ascendancyName and node.ascendancyName ~= "" then
                    allocatedAscIds[#allocatedAscIds + 1] = nid
                else
                    allocatedNodeIds[#allocatedNodeIds + 1] = nid
                end
                if node.allocMode == 1 or node.allocMode == 2 then
                    passiveWeaponSets[tostring(nid)] = node.allocMode
                end
            elseif node.isQuestReward or (node.isFreeAllocate and not (node.ascendancyName and node.ascendancyName ~= "")) then
                questRewardNodeIds[#questRewardNodeIds + 1] = nid
            end
        end
    end
    table.sort(allocatedNodeIds)
    table.sort(allocatedAscIds)
    table.sort(questRewardNodeIds)

    local attrOverrides = {}
    local variantOverrides = {}
    for nid, ov in pairs(b.spec.hashOverrides or {}) do
        if type(ov) == "table" then
            if ov.isAttribute and ov.dn then
                attrOverrides[tostring(nid)] = tostring(ov.dn)
            elseif ov.isMultipleChoiceVariant and ov.variantEffectId then
                local effId = opt_num(ov.variantEffectId)
                if effId and effId > 0 then
                    variantOverrides[tostring(nid)] = math.floor(effId)
                end
            end
        end
    end

    local equippedGear = {}
    for sName, slot in pairs(b.itemsTab.slots or {}) do
        local item = slot.selItemId and b.itemsTab.items[slot.selItemId]
        if item and item.raw and item.raw ~= "" then
            equippedGear[sName] = item.raw
        end
    end

    local skillSummaries = {}
    for idx, sg in ipairs(b.skillsTab.socketGroupList or {}) do
        if not sg.source and not sg.sourceItem and not sg.sourceNode then
            local gems = {}
            for _, g in ipairs(sg.gemList or {}) do
                gems[#gems + 1] = serialize_gem_obj(g)
            end
            local wSet = 0
            local s1 = (sg.set1 ~= false)
            local s2 = (sg.set2 ~= false)
            local s3 = (sg.set3 == true)
            if s1 and not s2 and not s3 then wSet = 1
            elseif not s1 and s2 and not s3 then wSet = 2
            elseif not s1 and not s2 and s3 then wSet = 3 end
            skillSummaries[#skillSummaries + 1] = {
                index = idx,
                label = sg.label or "",
                enabled = sg.enabled ~= false,
                isMain = (idx == clearIdx),
                isBoss = (bossIdx ~= nil and idx == bossIdx),
                includeInFullDPS = (sg.includeInFullDPS == true),
                weaponSet = wSet,
                gems = gems,
            }
        end
    end

    ARC_BRIDGE.state.lastSyncMs = GetTime() - t0
    ARC_BRIDGE.state.totalCalcs = ARC_BRIDGE.state.totalCalcs + 1
    collectgarbage("step", 200)

    return {
        ok = true,
        name = charData.name,
        className = opt_str(b.spec.curClassName) or opt_str(charData.class) or "",
        ascendancyName = b.spec.curAscendClassName or "",
        level = safe_u32(b.characterLevel or charData.level or 1),
        allocatedNodeIds = allocatedNodeIds,
        allocatedAscIds = allocatedAscIds,
        passiveWeaponSets = passiveWeaponSets,
        attributeOverrides = attrOverrides,
        questRewardNodeIds = questRewardNodeIds,
        variantOverrides = variantOverrides,
        equippedGear = equippedGear,
        equippedGearIcons = extract_equipped_gear_icons(charData, b),
        skills = skillSummaries,
        sheet = ARC_BRIDGE.get_character_sheet(),
        importMs = safe_u32(GetTime() - t0),
    }
end

-- ============================================================================
-- Omen v7.0 — PoB2-Weighted Craft & Currency Simulator
-- Exact 4-table affix resolution, caster element lockout, Two-Layer Weight
-- Provider, group-collapsed direct PoB2 eval (<65ms quick / <150ms full),
-- closed-form Exalt/Omen/Whittling/1-of-k Desecration/Essence/Bloodvial EV.
-- ============================================================================

local CRAFT_NON_HOMOG_TAGS = {
    unveiled_mod = true,
    amanamu_mod = true,
    ulaman_mod = true,
    kurgal_mod = true,
    conquerors_karui_mod = true,
    conquerors_ezomyte_mod = true,
    conquerors_maraketh_mod = true,
    conquerors_vampire_mod = true,
    historic_abyss_jewel_1 = true,
    historic_abyss_jewel_2 = true,
    heart_unique_jewel_prefix = true,
    heart_unique_jewel_suffix = true,
}

local CRAFT_BLOODVIAL_BY_TAG = {
    conquerors_ezomyte_mod = "Bloodvial of Eldra",
    conquerors_karui_mod = "Bloodvial of Komaki",
    conquerors_maraketh_mod = "Bloodvial of Rithva",
    conquerors_vampire_mod = "Bloodvial of Sevira",
}

local CRAFT_LORD_BY_TAG = {
    amanamu_mod = "Amanamu",
    ulaman_mod = "Ulaman",
    kurgal_mod = "Kurgal",
}

local function craft_trim(s)
    if type(s) ~= "string" then return "" end
    return (s:gsub("^%s+", ""):gsub("%s+$", ""))
end

local function load_craft_weights_overlay(forceReload)
    if not forceReload and ARC_BRIDGE.state.craftWeightsCache then
        return ARC_BRIDGE.state.craftWeightsCache
    end
    local res = {
        loaded = true,
        source = "pob2-eligibility-pool",
        updatedAt = "",
        weights = {},
        count = 0,
    }
    local okReq, dkjson = pcall(require, "dkjson")
    if not okReq or not dkjson or type(dkjson.decode) ~= "function" then
        ARC_BRIDGE.state.craftWeightsCache = res
        return res
    end

    local rtPath = (type(GetRuntimePath) == "function" and GetRuntimePath()) or ""
    local usrPath = (type(GetUserPath) == "function" and GetUserPath()) or ""
    local candidates = {}
    if rtPath ~= "" then
        candidates[#candidates + 1] = rtPath .. "/craft_weights.json"
        candidates[#candidates + 1] = rtPath .. "/../craft_weights.json"
    end
    if usrPath ~= "" then
        candidates[#candidates + 1] = usrPath .. "/craft_weights.json"
        candidates[#candidates + 1] = usrPath .. "/../pob2-runtime-user/craft_weights.json"
    end

    local bestEmpty = nil
    for _, path in ipairs(candidates) do
        local f = io.open(path, "r")
        if f then
            local raw = f:read("*a")
            f:close()
            if type(raw) == "string" and #raw > 2 then
                local obj = dkjson.decode(raw)
                if type(obj) == "table" and obj.schemaVersion == 1 and type(obj.weights) == "table" then
                    local clean = {}
                    local cnt = 0
                    for k, v in pairs(obj.weights) do
                        local n = opt_num(v)
                        if type(k) == "string" and k ~= "" and n and n > 0 then
                            clean[k] = n
                            cnt = cnt + 1
                        end
                    end
                    local parsed = {
                        loaded = true,
                        source = opt_str(obj.source) or "craft_weights.json",
                        updatedAt = opt_str(obj.updatedAt) or "",
                        weights = clean,
                        count = cnt,
                    }
                    if cnt > 0 then
                        ARC_BRIDGE.state.craftWeightsCache = parsed
                        return parsed
                    elseif not bestEmpty then
                        bestEmpty = parsed
                    end
                end
            end
        end
    end

    ARC_BRIDGE.state.craftWeightsCache = bestEmpty or res
    return ARC_BRIDGE.state.craftWeightsCache
end

function ARC_BRIDGE.reload_craft_weights()
    local w = load_craft_weights_overlay(true)
    return { ok = true, count = w.count, source = w.source }
end

local function normalize_mod_pattern(line)
    if type(line) ~= "string" then return "" end
    local s = line:gsub("{[^}]*}", "")
    s = s:gsub("%s*%([%a%s]+%)%s*$", "")
    -- Strip Ctrl+Alt+C inline roll ranges attached to numbers: "142(135-154)" -> "142"
    s = s:gsub("(%d+%.?%d*)%(%-?%d+%.?%d*%-%-?%d+%.?%d*%)", "%1")
    -- Replace template ranges "(10-20)" or "(-50-30)" -> "#"
    s = s:gsub("%(%-?%d+%.?%d*%-%-?%d+%.?%d*%)", "#")
    -- Replace numbers -> "#"
    s = s:gsub("%d+%.?%d*", "#")
    s = s:lower():gsub("%s+", " ")
    return craft_trim(s)
end

local function extract_line_numbers(line)
    local nums = {}
    if type(line) ~= "string" then return nums end
    local s = line:gsub("{[^}]*}", "")
    s = s:gsub("(%d+%.?%d*)%(%-?%d+%.?%d*%-%-?%d+%.?%d*%)", "%1")
    for nStr in s:gmatch("(%-?%d+%.?%d*)") do
        local n = tonumber(nStr)
        if n then nums[#nums + 1] = math.abs(n) end
    end
    return nums
end

local function extract_mod_ranges(mod)
    local ranges = {}
    if type(mod) ~= "table" then return ranges end
    for i = 1, #mod do
        local l = mod[i]
        if type(l) == "string" then
            local pos = 1
            while pos <= #l do
                local s1, e1, loS, hiS = l:find("%((%-?%d+%.?%d*)%-(%-?%d+%.?%d*)%)", pos)
                local s2, e2, numS = l:find("(%-?%d+%.?%d*)", pos)
                if s1 and (not s2 or s1 <= s2) then
                    local a, b = math.abs(tonumber(loS) or 0), math.abs(tonumber(hiS) or 0)
                    if a > b then a, b = b, a end
                    ranges[#ranges + 1] = { lo = a, hi = b, mid = (a + b) * 0.5 }
                    pos = e1 + 1
                elseif s2 then
                    local v = math.abs(tonumber(numS) or 0)
                    ranges[#ranges + 1] = { lo = v, hi = v, mid = v }
                    pos = e2 + 1
                else
                    break
                end
            end
        end
    end
    return ranges
end

local function mod_lines_pattern(mod)
    if type(mod) ~= "table" then return "", 0 end
    local parts = {}
    for i = 1, #mod do
        if type(mod[i]) == "string" and mod[i] ~= "" then
            parts[#parts + 1] = normalize_mod_pattern(mod[i])
        end
    end
    return table.concat(parts, "\n"), #parts
end

local function mod_text_display(mod)
    if type(mod) ~= "table" then return "" end
    local parts = {}
    for i = 1, #mod do
        if type(mod[i]) == "string" and mod[i] ~= "" then
            parts[#parts + 1] = mod[i]
        end
    end
    return table.concat(parts, " / ")
end

local function get_craft_mod_indices(b)
    if ARC_BRIDGE.state.craftModIndices then
        return ARC_BRIDGE.state.craftModIndices
    end
    local idx = {
        byAffix = {},
        byPattern = {},
    }
    local tablesToIndex = {
        { name = "Item", tbl = b.data and b.data.itemMods and b.data.itemMods.Item },
        { name = "Jewel", tbl = b.data and b.data.itemMods and b.data.itemMods.Jewel },
        { name = "Flask", tbl = b.data and b.data.itemMods and b.data.itemMods.Flask },
        { name = "Charm", tbl = b.data and b.data.itemMods and b.data.itemMods.Charm },
        { name = "Desecrated", tbl = b.data and b.data.itemMods and b.data.itemMods.Desecrated },
        { name = "Bloodmarked", tbl = b.data and b.data.itemMods and b.data.itemMods.Bloodmarked },
        { name = "Exclusive", tbl = b.data and b.data.itemMods and b.data.itemMods.Exclusive },
    }
    for _, spec in ipairs(tablesToIndex) do
        local byA = {}
        local byP = {}
        idx.byAffix[spec.name] = byA
        idx.byPattern[spec.name] = byP
        if type(spec.tbl) == "table" then
            for modId, mod in pairs(spec.tbl) do
                if type(mod) == "table" and type(mod[1]) == "string" and mod[1] ~= "" then
                    local patKey, lCnt = mod_lines_pattern(mod)
                    if patKey ~= "" then
                        local entry = {
                            modId = modId,
                            mod = mod,
                            sourceTable = spec.name,
                            patKey = patKey,
                            lineCount = lCnt,
                        }
                        local plist = byP[patKey]
                        if not plist then
                            plist = {}
                            byP[patKey] = plist
                        end
                        plist[#plist + 1] = entry

                        if type(mod.affix) == "string" and mod.affix ~= "" then
                            local al = mod.affix:lower()
                            local alist = byA[al]
                            if not alist then
                                alist = {}
                                byA[al] = alist
                            end
                            alist[#alist + 1] = entry
                        end
                    end
                end
            end
        end
    end
    ARC_BRIDGE.state.craftModIndices = idx
    return idx
end

local function primary_affix_table_name(item)
    local t = (item and item.base and item.base.type) or (item and item.type) or ""
    if t == "Jewel" then return "Jewel" end
    if t == "Flask" then return "Flask" end
    if t == "Charm" then return "Charm" end
    return "Item"
end

local function score_candidate_mod(item, cand, kindHint, patKey, rolledNums, effectiveIlvl, preferredTable)
    local mod = cand.mod
    local score = 0
    if cand.patKey == patKey then
        score = score + 100
    end
    if kindHint and kindHint ~= "" then
        if mod.type == kindHint then
            score = score + 50
        elseif mod.type == nil and cand.sourceTable == "Exclusive" then
            score = score + 25
        else
            score = score - 40
        end
    end
    if cand.sourceTable == preferredTable then
        score = score + 15
    elseif cand.sourceTable == "Exclusive" then
        score = score - 5
    end
    -- Check spawn weight against base tags only (never post-lockout!)
    if mod.weightKey and #mod.weightKey > 0 then
        local okW, w = pcall(function() return item:GetModSpawnWeight(mod) end)
        if okW and w and w > 0 then
            score = score + 40
        end
    end
    local lvl = safe_u32(mod.level)
    if effectiveIlvl > 0 and lvl <= effectiveIlvl then
        score = score + 20
    elseif effectiveIlvl > 0 and lvl > effectiveIlvl then
        score = score - 15
    end
    if #rolledNums > 0 then
        local ranges = extract_mod_ranges(mod)
        if #ranges == #rolledNums then
            local allIn = true
            local diffSum = 0
            for i = 1, #ranges do
                local v = rolledNums[i]
                local r = ranges[i]
                if v < (r.lo - 0.01) or v > (r.hi + 0.01) then
                    allIn = false
                end
                diffSum = diffSum + math.abs(v - r.mid)
            end
            if allIn then
                score = score + 35
            end
            score = score - math.min(10, diffSum * 0.01)
        end
    end
    return score
end

local function pick_best_mod_match(item, indices, tableOrder, affixName, kindHint, rawModLines, effectiveIlvl)
    local patParts = {}
    local rolledNums = {}
    for _, l in ipairs(rawModLines) do
        patParts[#patParts + 1] = normalize_mod_pattern(l)
        for _, n in ipairs(extract_line_numbers(l)) do
            rolledNums[#rolledNums + 1] = n
        end
    end
    local patKey = table.concat(patParts, "\n")
    local preferred = tableOrder[1]
    local bestCand = nil
    local bestScore = -1e9

    local function consider(list)
        if not list then return end
        for _, cand in ipairs(list) do
            -- Skip HandWraps false positives on non-Fists of Stone gloves (matching Item.lua:785)
            if not (cand.modId:match("^HandWraps") and not (item.name and item.name:match("Fists of Stone"))) then
                local sc = score_candidate_mod(item, cand, kindHint, patKey, rolledNums, effectiveIlvl, preferred)
                if sc > bestScore then
                    bestScore = sc
                    bestCand = cand
                end
            end
        end
    end

    local affixLo = (type(affixName) == "string" and affixName ~= "") and affixName:lower() or nil
    if affixLo then
        for _, tblName in ipairs(tableOrder) do
            local byA = indices.byAffix[tblName]
            if byA and byA[affixLo] then
                consider(byA[affixLo])
            end
        end
    end
    if not bestCand or bestScore < 100 then
        for _, tblName in ipairs(tableOrder) do
            local byP = indices.byPattern[tblName]
            if byP and byP[patKey] then
                consider(byP[patKey])
            end
        end
    end
    return bestCand
end

local function collect_mod_tags_list(mod, fallbackTags)
    local out = {}
    local seen = {}
    local src = (mod and type(mod.modTags) == "table" and #mod.modTags > 0) and mod.modTags or fallbackTags
    if type(src) == "table" then
        for _, t in ipairs(src) do
            if type(t) == "string" and t ~= "" and not seen[t] then
                seen[t] = true
                out[#out + 1] = t
            end
        end
    end
    return out
end

local function collect_granted_tags_list(mod)
    local out = {}
    local seen = {}
    if mod and type(mod.tags) == "table" then
        for k, v in pairs(mod.tags) do
            local t = (type(k) == "number" and type(v) == "string") and v or (v == true and type(k) == "string" and k) or nil
            if t and t ~= "" and not seen[t] then
                seen[t] = true
                out[#out + 1] = t
            end
        end
    end
    table.sort(out)
    return out
end

local function resolve_existing_affixes(b, item, rawText, effectiveIlvl)
    local indices = get_craft_mod_indices(b)
    local primaryTbl = primary_affix_table_name(item)
    local rawLines = {}
    for line in (rawText:gsub("\r\n", "\n"):gsub("\r", "\n") .. "\n"):gmatch("(.-)\n") do
        rawLines[#rawLines + 1] = craft_trim(line)
    end

    local unrevealedPrefixes = 0
    local unrevealedSuffixes = 0
    local hasAdvancedExplicitHeaders = false
    for _, l in ipairs(rawLines) do
        if l == "Desecrated Prefix" then
            unrevealedPrefixes = unrevealedPrefixes + 1
        elseif l == "Desecrated Suffix" then
            unrevealedSuffixes = unrevealedSuffixes + 1
        elseif l:match("^{%s*.-Modifier") and (l:find("Prefix", 1, true) or l:find("Suffix", 1, true)) then
            hasAdvancedExplicitHeaders = true
        end
    end

    local existing = {}
    local inferredAffixes = false

    -- Map normalized simItem.explicitModLines for Whittling / Essence removal tracking
    local simPats = {}
    local simUsed = {}
    for idx, ml in ipairs(item.explicitModLines or {}) do
        local lineTxt = ml.line or ""
        if ml.range and itemLib and itemLib.applyRange and lineTxt:find("%((%-?%d+%.?%d*)%-(%-?%d+%.?%d*)%)") then
            local okR, rLine = pcall(itemLib.applyRange, lineTxt:gsub("\n", " "), ml.range, ml.valueScalar, ml.corruptedRange)
            if okR and type(rLine) == "string" then lineTxt = rLine end
        end
        simPats[idx] = normalize_mod_pattern(lineTxt)
    end
    local function claim_sim_indices(modTextLines)
        local claimed = {}
        for _, rawL in ipairs(modTextLines) do
            local p = normalize_mod_pattern(rawL)
            for idx = 1, #simPats do
                if not simUsed[idx] and simPats[idx] == p then
                    simUsed[idx] = true
                    claimed[#claimed + 1] = idx
                    break
                end
            end
        end
        return claimed
    end

    if hasAdvancedExplicitHeaders then
        local i = 1
        while i <= #rawLines do
            local l = rawLines[i]
            if l:match("^{%s*") and l:match("}$") then
                local inner = craft_trim(l:sub(2, -2))
                local isImplicit = inner:find("Implicit", 1, true) ~= nil
                local isEnchant = inner:find("Enchant", 1, true) ~= nil or inner:find("Enhancement", 1, true) ~= nil
                local isRune = inner:find("Rune", 1, true) ~= nil or inner:find("Soul Core", 1, true) ~= nil
                local isPrefix = inner:find("Prefix", 1, true) ~= nil
                local isSuffix = inner:find("Suffix", 1, true) ~= nil
                if not isImplicit and not isEnchant and not isRune and (isPrefix or isSuffix) then
                    local kind = isPrefix and "Prefix" or "Suffix"
                    local isFractured = inner:find("Fractured", 1, true) ~= nil
                    local isDesecrated = inner:find("Desecrated", 1, true) ~= nil
                    local affixName = inner:match('Modifier%s+"(.-)"') or ""
                    local tierNum = tonumber(inner:match("%(Tier:%s*(%d+)%)"))

                    -- Parse trailing tags after em-dash, en-dash, or " - "
                    local fallbackTags = {}
                    local tagPart = inner:match("\226\128\148%s*(.+)$")
                        or inner:match("\226\128\147%s*(.+)$")
                        or inner:match("%s%-%s+(.+)$")
                    if tagPart then
                        tagPart = tagPart:gsub("%s+%-%s+%d+%%?.*$", "")
                        for rawTag in tagPart:gmatch("[^,]+") do
                            local nt = craft_trim(rawTag):lower():gsub("%s+", "_")
                            if nt ~= "" then fallbackTags[#fallbackTags + 1] = nt end
                        end
                    end

                    -- Gather mod lines belonging to this header
                    local modLines = {}
                    local j = i + 1
                    while j <= #rawLines do
                        local nl = rawLines[j]
                        if nl == "" or nl == "--------" or nl:match("^{%s*") or nl == "Desecrated Prefix" or nl == "Desecrated Suffix"
                            or nl == "Corrupted" or nl == "Twice Corrupted" or nl == "Sanctified" or nl == "Mirrored"
                        then
                            break
                        end
                        if not nl:match("^%(") then
                            modLines[#modLines + 1] = nl
                        end
                        j = j + 1
                    end
                    i = j

                    if #modLines > 0 then
                        local tblOrder = { primaryTbl, "Desecrated", "Bloodmarked", "Exclusive" }
                        if isDesecrated then
                            tblOrder = { "Desecrated", primaryTbl, "Bloodmarked", "Exclusive" }
                        elseif affixName:lower() == "of blood" then
                            tblOrder = { "Bloodmarked", primaryTbl, "Desecrated", "Exclusive" }
                        end
                        local matched = pick_best_mod_match(item, indices, tblOrder, affixName, kind, modLines, effectiveIlvl)
                        local isBloodmarked = (matched and matched.sourceTable == "Bloodmarked") or (affixName:lower() == "of blood")
                        if isBloodmarked then isFractured = true end
                        if matched and matched.sourceTable == "Desecrated" then isDesecrated = true end
                        local cleanTextLines = {}
                        for _, mlTxt in ipairs(modLines) do
                            cleanTextLines[#cleanTextLines + 1] = mlTxt:gsub("(%d+%.?%d*)%(%-?%d+%.?%d*%-%-?%d+%.?%d*%)", "%1")
                        end
                        existing[#existing + 1] = {
                            kind = kind,
                            modId = matched and matched.modId or "",
                            affix = (matched and matched.mod.affix ~= "" and matched.mod.affix) or affixName,
                            text = table.concat(cleanTextLines, " / "),
                            group = (matched and matched.mod.group) or "",
                            level = matched and safe_u32(matched.mod.level) or 1,
                            tier = tierNum,
                            sourceTable = matched and matched.sourceTable or "Custom",
                            fractured = isFractured,
                            desecrated = isDesecrated,
                            bloodmarked = isBloodmarked,
                            inferred = false,
                            modTags = collect_mod_tags_list(matched and matched.mod, fallbackTags),
                            grantedTags = collect_granted_tags_list(matched and matched.mod),
                            modData = matched and matched.mod or nil,
                            simLineIndices = claim_sim_indices(modLines),
                        }
                    end
                else
                    i = i + 1
                end
            else
                i = i + 1
            end
        end
    else
        -- Plain Ctrl+C / OAuth / PoB2 XML fallback via normalized #-pattern reverse-matcher
        local expLines = item.explicitModLines or {}
        if #expLines > 0 then
            inferredAffixes = true
        end
        local tblOrder = { primaryTbl, "Desecrated", "Bloodmarked", "Exclusive" }
        local i = 1
        while i <= #expLines do
            local ml = expLines[i]
            local l1 = craft_trim((ml and ml.line) or "")
            if l1 == "" or l1 == "Desecrated Prefix" or l1 == "Desecrated Suffix" then
                i = i + 1
            else
                if ml.range and itemLib and itemLib.applyRange and l1:find("%((%-?%d+%.?%d*)%-(%-?%d+%.?%d*)%)") then
                    local okR, rLine = pcall(itemLib.applyRange, l1:gsub("\n", " "), ml.range, ml.valueScalar, ml.corruptedRange)
                    if okR and type(rLine) == "string" then l1 = rLine end
                end
                local matched = nil
                local consumed = 1
                local usedLines = { l1 }
                local simIdxs = { i }

                -- Try 2-line hybrid match first
                if i + 1 <= #expLines then
                    local ml2 = expLines[i + 1]
                    local l2 = craft_trim((ml2 and ml2.line) or "")
                    if l2 ~= "" and l2 ~= "Desecrated Prefix" and l2 ~= "Desecrated Suffix" then
                        if ml2.range and itemLib and itemLib.applyRange and l2:find("%((%-?%d+%.?%d*)%-(%-?%d+%.?%d*)%)") then
                            local okR2, rLine2 = pcall(itemLib.applyRange, l2:gsub("\n", " "), ml2.range, ml2.valueScalar, ml2.corruptedRange)
                            if okR2 and type(rLine2) == "string" then l2 = rLine2 end
                        end
                        local pairCand = pick_best_mod_match(item, indices, tblOrder, nil, nil, { l1, l2 }, effectiveIlvl)
                        if pairCand and pairCand.lineCount == 2 then
                            matched = pairCand
                            consumed = 2
                            usedLines = { l1, l2 }
                            simIdxs = { i, i + 1 }
                        end
                    end
                end
                if not matched then
                    matched = pick_best_mod_match(item, indices, tblOrder, nil, nil, { l1 }, effectiveIlvl)
                end

                local isBloodmarked = (matched and matched.sourceTable == "Bloodmarked") or false
                local isFractured = (ml.fractured == true) or isBloodmarked
                local isDesecrated = (ml.desecrated == true) or (matched and matched.sourceTable == "Desecrated") or false
                local kind = (matched and matched.mod.type) or (ml.prefix and "Prefix") or (ml.suffix and "Suffix") or "Unknown"

                existing[#existing + 1] = {
                    kind = kind,
                    modId = matched and matched.modId or "",
                    affix = (matched and matched.mod.affix) or "",
                    text = table.concat(usedLines, " / "),
                    group = (matched and matched.mod.group) or "",
                    level = matched and safe_u32(matched.mod.level) or 1,
                    tier = nil,
                    sourceTable = matched and matched.sourceTable or "Custom",
                    fractured = isFractured,
                    desecrated = isDesecrated,
                    bloodmarked = isBloodmarked,
                    inferred = true,
                    modTags = collect_mod_tags_list(matched and matched.mod, ml.modTags),
                    grantedTags = collect_granted_tags_list(matched and matched.mod),
                    modData = matched and matched.mod or nil,
                    simLineIndices = simIdxs,
                }
                i = i + consumed
            end
        end
    end

    return existing, unrevealedPrefixes, unrevealedSuffixes, inferredAffixes
end

local function fast_spawn_weight(effectiveTags, mod)
    if not effectiveTags or not mod then return 0 end
    local wk = mod.weightKey
    if not wk then return 0 end
    local wv = mod.weightVal
    local weight = 0
    for i = 1, #wk do
        if effectiveTags[wk[i]] then
            weight = (wv and wv[i]) or 0
            break
        end
    end
    if weight > 0 and mod.weightMultiplierKey then
        local mk = mod.weightMultiplierKey
        local mv = mod.weightMultiplierVal
        for i = 1, #mk do
            if effectiveTags[mk[i]] then
                weight = weight * ((mv and mv[i]) or 100) / 100
                break
            end
        end
    end
    return weight
end

local function fast_mod_mid_magnitude(mod)
    if type(mod) ~= "table" then return 1.0 end
    local total = 0
    local count = 0
    for i = 1, #mod do
        local l = mod[i]
        if type(l) == "string" then
            local pos = 1
            while pos <= #l do
                local s1, e1, loS, hiS = l:find("%((%-?%d+%.?%d*)%-(%-?%d+%.?%d*)%)", pos)
                local s2, e2, numS = l:find("(%-?%d+%.?%d*)", pos)
                if s1 and (not s2 or s1 <= s2) then
                    total = total + (math.abs(tonumber(loS) or 0) + math.abs(tonumber(hiS) or 0)) * 0.5
                    count = count + 1
                    pos = e1 + 1
                elseif s2 then
                    total = total + math.abs(tonumber(numS) or 0)
                    count = count + 1
                    pos = e2 + 1
                else
                    break
                end
            end
        end
    end
    if count == 0 then return 1.0 end
    return total
end

local function compute_ilvl_breakpoints(item, effectiveTags, occupiedGroups, ilvl)
    if ilvl <= 0 or not item or not item.affixes then return {} end
    local bestByKey = {}
    local maxLvlByGroup = {}
    local candidates = {}

    for modId, mod in pairs(item.affixes) do
        if type(mod) == "table" and (mod.type == "Prefix" or mod.type == "Suffix") and mod.group then
            if fast_spawn_weight(effectiveTags, mod) > 0 then
                local ml = safe_u32(mod.level)
                if ml > (maxLvlByGroup[mod.group] or 0) then
                    maxLvlByGroup[mod.group] = ml
                end
                if not occupiedGroups[mod.group] and ml > ilvl and ml <= (ilvl + 4) then
                    candidates[#candidates + 1] = { modId = modId, mod = mod, ml = ml }
                end
            end
        end
    end

    for _, c in ipairs(candidates) do
        local modId, mod, ml = c.modId, c.mod, c.ml
        local txt = mod_text_display(mod)
        local score = 10
        if txt:find("to Level of", 1, true) then score = score + 60 end
        if txt:find("Movement Speed", 1, true) then score = score + 45 end
        if txt:find("Physical Damage", 1, true) or txt:find("Spell Damage", 1, true) then score = score + 35 end
        if txt:find("Attack Speed", 1, true) or txt:find("Cast Speed", 1, true) or txt:find("Critical", 1, true) then score = score + 30 end
        if txt:find("maximum Life", 1, true) or txt:find("Energy Shield", 1, true) or txt:find("Spirit", 1, true) then score = score + 25 end
        if txt:find("Resistance", 1, true) then score = score + 18 end
        if ml == maxLvlByGroup[mod.group] then score = score + 20 end

        local key = mod.group .. ":" .. tostring(ml)
        local prev = bestByKey[key]
        if not prev or score > prev._score then
            bestByKey[key] = {
                level = ml,
                kind = mod.type,
                group = mod.group,
                modId = modId,
                affix = mod.affix or "",
                text = txt,
                summary = string.format("ilvl %d unlocks %s (%s)", ml, txt, mod.type),
                _score = score,
            }
        end
    end

    local list = {}
    for _, v in pairs(bestByKey) do
        list[#list + 1] = v
    end
    table.sort(list, function(a, c)
        if a._score ~= c._score then return a._score > c._score end
        if a.level ~= c.level then return a.level < c.level end
        return a.modId < c.modId
    end)
    local out = {}
    for k = 1, math.min(5, #list) do
        local e = list[k]
        out[#out + 1] = {
            level = e.level,
            kind = e.kind,
            group = e.group,
            modId = e.modId,
            affix = e.affix,
            text = e.text,
            summary = e.summary,
        }
    end
    return out
end

local function compute_mid_magnitude(resolvedLines)
    local total = 0
    local count = 0
    for _, l in ipairs(resolvedLines) do
        if type(l) == "string" then
            for nStr in l:gmatch("(%-?%d+%.?%d*)") do
                local n = tonumber(nStr)
                if n then
                    total = total + math.abs(n)
                    count = count + 1
                end
            end
        end
    end
    if count == 0 then return 1.0 end
    return total
end

local function get_parsed_craft_mod(cacheKey, modData, overrideLines)
    ARC_BRIDGE.state.craftModParseCache = ARC_BRIDGE.state.craftModParseCache or {}
    local cache = ARC_BRIDGE.state.craftModParseCache
    if cacheKey and cache[cacheKey] then
        return cache[cacheKey]
    end
    local srcLines = overrideLines or modData
    local parsedLines = {}
    local resolvedTexts = {}
    if type(srcLines) == "table" then
        for i = 1, #srcLines do
            local rawL = srcLines[i]
            if type(rawL) == "string" and rawL ~= "" and not rawL:find("{0:", 1, true) then
                local resolved = rawL
                if itemLib and itemLib.applyRange and rawL:find("%((%-?%d+%.?%d*)%-(%-?%d+%.?%d*)%)") then
                    local okR, rLine = pcall(itemLib.applyRange, rawL, 0.5)
                    if okR and type(rLine) == "string" and rLine ~= "" then
                        resolved = rLine
                    end
                end
                resolvedTexts[#resolvedTexts + 1] = resolved
                local okP, mList, extra = pcall(modLib.parseMod, resolved)
                if okP and type(mList) == "table" and #mList > 0 and not extra then
                    parsedLines[#parsedLines + 1] = {
                        line = resolved,
                        modList = mList,
                        modTags = (modData and modData.modTags) or {},
                        custom = true,
                    }
                end
            end
        end
    end
    local entry = {
        lines = parsedLines,
        resolvedText = table.concat(resolvedTexts, " / "),
        midMagnitude = compute_mid_magnitude(resolvedTexts),
        parseable = (#parsedLines > 0),
    }
    if cacheKey then
        cache[cacheKey] = entry
    end
    return entry
end

local function resolve_craft_slot(b, item, explicitSlot)
    local normExplicit = normalize_slot_name(explicitSlot)
    local baseType = (item and item.base and item.base.type) or (item and item.type) or ""

    if baseType == "Jewel" then
        if normExplicit and b.itemsTab.slots[normExplicit] and not b.itemsTab.slots[normExplicit].inactive then
            return normExplicit, false
        end
        local jNames = {}
        for sName, slot in pairs(b.itemsTab.slots or {}) do
            if type(sName) == "string" and sName:find("^Jewel ") and not slot.inactive then
                jNames[#jNames + 1] = sName
            end
        end
        table.sort(jNames)
        if #jNames > 0 then
            return jNames[1], false
        end
        return nil, true -- synthetic jewel node eval!
    end

    local validSlots = get_valid_candidate_slots(b, item, normExplicit)
    if #validSlots > 0 then
        if normExplicit then
            return validSlots[1], false
        end
        -- Prefer slot holding an item with the same name or empty slot, else first valid slot
        for _, sName in ipairs(validSlots) do
            local sl = b.itemsTab.slots[sName]
            local eq = sl and sl.selItemId and b.itemsTab.items[sl.selItemId]
            if eq and item.name and eq.name == item.name then
                return sName, false
            end
        end
        return validSlots[1], false
    end

    -- Fallback: allow off-archetype crafting inspection (e.g. hovering a Wand while wearing a Crossbow)
    if normExplicit and b.itemsTab.slots[normExplicit] then
        return normExplicit, false
    end
    local primary = item:GetPrimarySlot()
    if primary == "Focus" then primary = "Weapon 2" end
    if primary and b.itemsTab.slots[primary] then
        return primary, false
    end
    if baseType == "Shield" or baseType == "Focus" or baseType == "Quiver" or baseType == "Buckler" then
        if b.itemsTab.slots["Weapon 2"] then return "Weapon 2", false end
    end
    if item.base and (item.base.weapon or baseType == "Wand" or baseType == "Staff" or baseType == "Sceptre") then
        if b.itemsTab.slots["Weapon 1"] then return "Weapon 1", false end
    end
    return nil, false
end

local function median_number(nums)
    if not nums or #nums == 0 then return nil end
    table.sort(nums)
    local n = #nums
    local mid = math.floor((n + 1) / 2)
    if n % 2 == 1 then
        return nums[mid]
    end
    return (nums[mid] + nums[mid + 1]) * 0.5
end

local function apply_pool_weights(groupsList, weightsOverlay)
    local wMap = (weightsOverlay and weightsOverlay.weights) or {}
    local anyMatched = false
    local globalMapped = {}

    if weightsOverlay and weightsOverlay.count > 0 then
        for _, g in ipairs(groupsList) do
            for _, t in ipairs(g.tiers) do
                local w = wMap[t.modId]
                if w and w > 0 then
                    anyMatched = true
                    globalMapped[#globalMapped + 1] = w
                end
            end
        end
    end

    if not anyMatched then
        for _, g in ipairs(groupsList) do
            local gw = 0
            for _, t in ipairs(g.tiers) do
                t.weight = 1.0
                t.weightEstimated = true
                gw = gw + 1.0
            end
            g.groupWeight = gw
        end
        return "estimated_pool"
    end

    local globalMed = median_number(globalMapped) or 1000.0
    for _, g in ipairs(groupsList) do
        local gMapped = {}
        for _, t in ipairs(g.tiers) do
            local w = wMap[t.modId]
            if w and w > 0 then
                gMapped[#gMapped + 1] = w
            end
        end
        local gMed = median_number(gMapped) or globalMed
        local gw = 0
        for _, t in ipairs(g.tiers) do
            local w = wMap[t.modId]
            if w and w > 0 then
                t.weight = w
                t.weightEstimated = false
            else
                t.weight = gMed
                t.weightEstimated = true
            end
            gw = gw + t.weight
        end
        g.groupWeight = gw
    end
    return "weighted"
end

local function build_top_hits(tiers, totalW)
    if not tiers or #tiers == 0 or totalW <= 0 then return {} end
    local byGroup = {}
    for _, t in ipairs(tiers) do
        local gk = (t.kind or "") .. "|" .. (t.group or t.modId)
        local rec = byGroup[gk]
        if not rec then
            byGroup[gk] = {
                group = t.group or t.modId,
                modId = t.modId,
                kind = t.kind,
                text = t.text,
                level = t.level,
                deltaDpsPct = t.deltaDpsPct,
                deltaEhpPct = t.deltaEhpPct,
                deltaScore = t.deltaScore,
                weight = t.weight,
            }
        else
            rec.weight = rec.weight + t.weight
            if t.deltaScore > rec.deltaScore then
                rec.modId = t.modId
                rec.text = t.text
                rec.level = t.level
                rec.deltaDpsPct = t.deltaDpsPct
                rec.deltaEhpPct = t.deltaEhpPct
                rec.deltaScore = t.deltaScore
            end
        end
    end
    local arr = {}
    for _, rec in pairs(byGroup) do
        if rec.deltaScore > 0.01 then
            rec.oddsPct = round_n((rec.weight / totalW) * 100.0, 2)
            arr[#arr + 1] = rec
        end
    end
    table.sort(arr, function(a, c)
        if a.deltaScore ~= c.deltaScore then return a.deltaScore > c.deltaScore end
        return a.oddsPct > c.oddsPct
    end)
    local out = {}
    for k = 1, math.min(3, #arr) do
        local r = arr[k]
        out[#out + 1] = {
            group = r.group,
            modId = r.modId,
            kind = r.kind,
            text = r.text,
            level = r.level,
            deltaDpsPct = round_n(r.deltaDpsPct, 2),
            deltaEhpPct = round_n(r.deltaEhpPct, 2),
            deltaScore = round_n(r.deltaScore, 2),
            oddsPct = r.oddsPct,
        }
    end
    return out
end

local function eval_single_draw_ev(id, name, category, currencyItems, minLevel, tiers, offsetDps, offsetEhp, offsetScore, brickWarning, warningText)
    local filtered = {}
    local totalW = 0
    for _, t in ipairs(tiers) do
        if t.level >= minLevel and t.weight > 0 then
            filtered[#filtered + 1] = t
            totalW = totalW + t.weight
        end
    end
    if #filtered == 0 or totalW <= 0 then
        return nil
    end
    local offD = offsetDps or 0
    local offE = offsetEhp or 0
    local offS = offsetScore or 0
    local sumD, sumE, sumS = 0, 0, 0
    local hitW, bigW = 0, 0
    for _, t in ipairs(filtered) do
        local w = t.weight
        local d = t.deltaDpsPct + offD
        local e = t.deltaEhpPct + offE
        local s = t.deltaScore + offS
        sumD = sumD + w * d
        sumE = sumE + w * e
        sumS = sumS + w * s
        if s >= 1.0 then hitW = hitW + w end
        if s >= 3.0 then bigW = bigW + w end
    end
    return {
        id = id,
        name = name,
        category = category,
        currencyItems = currencyItems,
        minLevel = minLevel,
        poolSize = #filtered,
        evDpsPct = round_n(sumD / totalW, 2),
        evEhpPct = round_n(sumE / totalW, 2),
        evScore = round_n(sumS / totalW, 2),
        hitChancePct = round_n((hitW / totalW) * 100.0, 1),
        bigHitChancePct = round_n((bigW / totalW) * 100.0, 1),
        brickWarning = brickWarning == true,
        warning = warningText,
        topHits = build_top_hits(filtered, totalW),
    }
end

-- Exact analytical 2-draw without-group-replacement EV respecting openPrefixes & openSuffixes caps
-- Uses exact O(n1+n2) two-pointer sweep over sorted group tiers for hitProb / bigProb (no Jensen distortion!).
local function eval_two_draw_ev(id, name, category, currencyItems, minLevel, tiers, openP, openS)
    if (openP + openS) < 2 then return nil end
    local byGroup = {}
    local gList = {}
    local totalPoolSize = 0
    for _, t in ipairs(tiers) do
        if t.level >= minLevel and t.weight > 0 then
            totalPoolSize = totalPoolSize + 1
            local gk = (t.kind or "") .. "|" .. (t.group or t.modId)
            local rec = byGroup[gk]
            if not rec then
                rec = { kind = t.kind, w = 0, wd = 0, we = 0, ws = 0, tiers = {} }
                byGroup[gk] = rec
                gList[#gList + 1] = rec
            end
            rec.w = rec.w + t.weight
            rec.wd = rec.wd + t.weight * t.deltaDpsPct
            rec.we = rec.we + t.weight * t.deltaEhpPct
            rec.ws = rec.ws + t.weight * t.deltaScore
            rec.tiers[#rec.tiers + 1] = { w = t.weight, s = t.deltaScore }
        end
    end
    if #gList < 2 then return nil end

    local wP, wdP, weP, wsP = 0, 0, 0, 0
    local wS, wdS, weS, wsS = 0, 0, 0, 0
    for _, g in ipairs(gList) do
        table.sort(g.tiers, function(a, b) return a.s < b.s end)
        local nT = #g.tiers
        local sufW = {}
        sufW[nT + 1] = 0.0
        for idx = nT, 1, -1 do
            sufW[idx] = sufW[idx + 1] + g.tiers[idx].w
        end
        g.sufW = sufW
        if g.kind == "Prefix" then
            wP = wP + g.w; wdP = wdP + g.wd; weP = weP + g.we; wsP = wsP + g.ws
        elseif g.kind == "Suffix" then
            wS = wS + g.w; wdS = wdS + g.wd; weS = weS + g.we; wsS = wsS + g.ws
        end
    end
    local wAll = wP + wS
    if wAll <= 0 then return nil end
    local wdAll, weAll, wsAll = wdP + wdS, weP + weS, wsP + wsS

    local function pair_threshold_weight(g1, g2, thresh)
        local t1 = g1.tiers
        local t2 = g2.tiers
        local sufW2 = g2.sufW
        local n1, n2 = #t1, #t2
        local ptr = n2
        local acc = 0.0
        for a = 1, n1 do
            local s1 = t1[a].s
            while ptr >= 1 and (s1 + t2[ptr].s) >= thresh do
                ptr = ptr - 1
            end
            local w2Match = sufW2[ptr + 1]
            if w2Match > 0 then
                acc = acc + t1[a].w * w2Match
            end
        end
        return acc
    end

    local evD, evE, evS = 0, 0, 0
    local hitProb, bigProb = 0, 0
    for i = 1, #gList do
        local g1 = gList[i]
        local p1 = g1.w / wAll
        local muD1, muE1, muS1 = g1.wd / g1.w, g1.we / g1.w, g1.ws / g1.w

        local wRem, wdRem, weRem, wsRem
        local onlyOtherKind = nil
        if g1.kind == "Prefix" and openP == 1 then
            wRem, wdRem, weRem, wsRem = wS, wdS, weS, wsS
            onlyOtherKind = "Suffix"
        elseif g1.kind == "Suffix" and openS == 1 then
            wRem, wdRem, weRem, wsRem = wP, wdP, weP, wsP
            onlyOtherKind = "Prefix"
        else
            wRem = wAll - g1.w
            wdRem = wdAll - g1.wd
            weRem = weAll - g1.we
            wsRem = wsAll - g1.ws
        end

        if wRem > 0 then
            evD = evD + p1 * (muD1 + wdRem / wRem)
            evE = evE + p1 * (muE1 + weRem / wRem)
            evS = evS + p1 * (muS1 + wsRem / wRem)
            local invDenom = 1.0 / (g1.w * wRem)
            for j = 1, #gList do
                if j ~= i then
                    local g2 = gList[j]
                    if not onlyOtherKind or g2.kind == onlyOtherKind then
                        local wHitPair = pair_threshold_weight(g1, g2, 1.0)
                        if wHitPair > 0 then
                            hitProb = hitProb + p1 * (wHitPair * invDenom)
                        end
                        local wBigPair = pair_threshold_weight(g1, g2, 3.0)
                        if wBigPair > 0 then
                            bigProb = bigProb + p1 * (wBigPair * invDenom)
                        end
                    end
                end
            end
        else
            evD = evD + p1 * muD1
            evE = evE + p1 * muE1
            evS = evS + p1 * muS1
            for _, t1 in ipairs(g1.tiers) do
                local pt1 = t1.w / wAll
                if t1.s >= 1.0 then hitProb = hitProb + pt1 end
                if t1.s >= 3.0 then bigProb = bigProb + pt1 end
            end
        end
    end

    if hitProb < 0.0 then hitProb = 0.0 elseif hitProb > 1.0 then hitProb = 1.0 end
    if bigProb < 0.0 then bigProb = 0.0 elseif bigProb > 1.0 then bigProb = 1.0 end

    local filtered = {}
    for _, t in ipairs(tiers) do
        if t.level >= minLevel and t.weight > 0 then filtered[#filtered + 1] = t end
    end
    return {
        id = id,
        name = name,
        category = category,
        currencyItems = currencyItems,
        minLevel = minLevel,
        poolSize = totalPoolSize,
        evDpsPct = round_n(evD, 2),
        evEhpPct = round_n(evE, 2),
        evScore = round_n(evS, 2),
        hitChancePct = round_n(hitProb * 100.0, 1),
        bigHitChancePct = round_n(bigProb * 100.0, 1),
        brickWarning = false,
        warning = nil,
        topHits = build_top_hits(filtered, wAll),
    }
end

-- Exact 1-of-k order-statistic EV: E[max of k] = sum_b E[X | b] * (F_end^k - F_{start-1}^k)
-- Collapses contiguous equal-deltaScore blocks via weight-averaging to eliminate alphabetical tie bias.
local function eval_order_stat_ev(id, name, category, currencyItems, minLevel, tiers, kChoices)
    local filtered = {}
    local totalW = 0
    for _, t in ipairs(tiers) do
        if t.level >= minLevel and t.weight > 0 then
            filtered[#filtered + 1] = t
            totalW = totalW + t.weight
        end
    end
    if #filtered == 0 or totalW <= 0 then
        return nil
    end
    table.sort(filtered, function(a, c)
        if a.deltaScore ~= c.deltaScore then return a.deltaScore < c.deltaScore end
        return a.modId < c.modId
    end)

    local k = math.max(1, kChoices or 3)
    local fPrev = 0.0
    local cumW = 0.0
    local evD, evE, evS = 0.0, 0.0, 0.0
    local missW, missBigW = 0.0, 0.0

    local i = 1
    while i <= #filtered do
        local blkScore = filtered[i].deltaScore
        local blkW, blkWD, blkWE, blkWS = 0.0, 0.0, 0.0, 0.0
        local j = i
        while j <= #filtered and filtered[j].deltaScore == blkScore do
            local t = filtered[j]
            blkW = blkW + t.weight
            blkWD = blkWD + t.weight * t.deltaDpsPct
            blkWE = blkWE + t.weight * t.deltaEhpPct
            blkWS = blkWS + t.weight * t.deltaScore
            if t.deltaScore < 1.0 then missW = missW + t.weight end
            if t.deltaScore < 3.0 then missBigW = missBigW + t.weight end
            j = j + 1
        end
        cumW = cumW + blkW
        local fEnd = (j > #filtered) and 1.0 or (cumW / totalW)
        local pBlock = (fEnd ^ k) - (fPrev ^ k)
        if blkW > 0 then
            evD = evD + (blkWD / blkW) * pBlock
            evE = evE + (blkWE / blkW) * pBlock
            evS = evS + (blkWS / blkW) * pBlock
        end
        fPrev = fEnd
        i = j
    end

    local hitProb = 1.0 - ((missW / totalW) ^ k)
    local bigProb = 1.0 - ((missBigW / totalW) ^ k)

    return {
        id = id,
        name = name,
        category = category,
        currencyItems = currencyItems,
        minLevel = minLevel,
        poolSize = #filtered,
        evDpsPct = round_n(evD, 2),
        evEhpPct = round_n(evE, 2),
        evScore = round_n(evS, 2),
        hitChancePct = round_n(math.max(0.0, math.min(100.0, hitProb * 100.0)), 1),
        bigHitChancePct = round_n(math.max(0.0, math.min(100.0, bigProb * 100.0)), 1),
        brickWarning = false,
        warning = nil,
        topHits = build_top_hits(filtered, totalW),
    }
end

local function resolve_essence_item_key(item)
    if not item or not item.base then return nil end
    local t = item.type or item.base.type or ""
    if t == "Staff" and item.base.subType == "Warstaff" then
        return "Warstaff"
    end
    if t == "Shield" then
        local tags = item.base.tags or {}
        if tags.dex_shield then return "Buckler" end
        if tags.str_dex_shield then return "Targe" end
        if tags.str_int_shield then return "CrestShield" end
        return "TowerShield"
    end
    if t == "Trap" then
        return "TrapTool"
    end
    return t
end

local function expand_essence_placeholder(modId, modData, item)
    if type(modId) ~= "string" then return nil end
    local tags = (item and item.base and item.base.tags) or {}
    local rawLine = (modData and modData[1]) or ""

    -- Expand EssenceDisplayDefences1-4 based on item's actual defence tags
    if modId:match("^EssenceDisplayDefences") then
        local rangeTok = rawLine:match("(%([%d%.]+%-[%d%.]+%)%%)") or "(50-60)%"
        local defStr = "Armour, Evasion and Energy Shield"
        if tags.str_dex_int_armour then
            defStr = "Armour, Evasion and Energy Shield"
        elseif tags.str_dex_armour then
            defStr = "Armour and Evasion"
        elseif tags.str_int_armour then
            defStr = "Armour and Energy Shield"
        elseif tags.dex_int_armour then
            defStr = "Evasion and Energy Shield"
        elseif tags.str_armour then
            defStr = "Armour"
        elseif tags.dex_armour then
            defStr = "Evasion Rating"
        elseif tags.int_armour then
            defStr = "Energy Shield"
        end
        return { { rangeTok .. " increased " .. defStr } }
    end

    -- Expand EssenceDisplayAttributes1/2/3/4/5 -> evaluate Str, Dex, Int and average
    if modId:match("^EssenceDisplayAttributes") then
        if modId == "EssenceDisplayAttributes5" then
            local rangeTok = rawLine:match("(%([%d%.]+%-[%d%.]+%)%%)") or "(7-10)%"
            return {
                { rangeTok .. " increased Strength" },
                { rangeTok .. " increased Dexterity" },
                { rangeTok .. " increased Intelligence" },
            }
        else
            local rangeTok = rawLine:match("(%+%([%d%.]+%-[%d%.]+%))") or "+(17-20)"
            return {
                { rangeTok .. " to Strength" },
                { rangeTok .. " to Dexterity" },
                { rangeTok .. " to Intelligence" },
            }
        end
    end
    return nil
end

local function select_bone_names(item)
    local t = (item and item.base and item.base.type) or (item and item.type) or ""
    if t == "Jewel" then
        return "Preserved Cranium", nil, nil
    end
    if t == "Ring" or t == "Amulet" or t == "Belt" then
        return "Preserved Collarbone", "Ancient Collarbone", "Gnawed Collarbone"
    end
    if (item and item.base and item.base.weapon) or t == "Wand" or t == "Staff" or t == "Sceptre" or t == "Quiver" then
        return "Preserved Jawbone", "Ancient Jawbone", "Gnawed Jawbone"
    end
    return "Preserved Rib", "Ancient Rib", "Gnawed Rib"
end

local function is_res_near_cap_group(groupName, modTags, baseM)
    local g = (groupName or ""):lower()
    if g:find("fireresist", 1, true) then
        return (baseM.fireRes >= (baseM.fireResMax - 35))
    elseif g:find("coldresist", 1, true) then
        return (baseM.coldRes >= (baseM.coldResMax - 35))
    elseif g:find("lightningresist", 1, true) then
        return (baseM.lightRes >= (baseM.lightResMax - 35))
    elseif g:find("chaosresist", 1, true) then
        return (baseM.chaosRes >= (baseM.chaosResMax - 35))
    elseif g:find("allresist", 1, true) then
        return (baseM.fireRes >= (baseM.fireResMax - 35))
            or (baseM.coldRes >= (baseM.coldResMax - 35))
            or (baseM.lightRes >= (baseM.lightResMax - 35))
    end
    if type(modTags) == "table" then
        for _, mt in ipairs(modTags) do
            if mt == "resistance" then
                return (baseM.fireRes >= (baseM.fireResMax - 35))
                    or (baseM.coldRes >= (baseM.coldResMax - 35))
                    or (baseM.lightRes >= (baseM.lightResMax - 35))
            end
        end
    end
    return false
end

local function is_crit_near_cap_group(groupName, baseM)
    if baseM.critChance < 65.0 then return false end
    local g = (groupName or ""):lower()
    return g:find("crit", 1, true) ~= nil and g:find("chance", 1, true) ~= nil
end

local CRAFT_DEFENSIVE_TAGS = {
    defences = true,
    life = true,
    armour = true,
    evasion = true,
    energy_shield = true,
    resistance = true,
    elemental_resistance = true,
    fire_resistance = true,
    cold_resistance = true,
    lightning_resistance = true,
    chaos_resistance = true,
    attribute = true,
    block = true,
    mana = true,
    resource = true,
    aura = true,
    curse = true,
}

local function classify_mod_eval_flags(modTags, modText)
    local needsEhp = false
    local needsSkills = false
    if type(modTags) ~= "table" or #modTags == 0 then
        needsEhp = true
    else
        for _, mt in ipairs(modTags) do
            if CRAFT_DEFENSIVE_TAGS[mt] then needsEhp = true end
            if mt == "gem" or mt == "aura" or mt == "curse" or mt == "minion" then needsSkills = true end
        end
    end
    if type(modText) == "string" then
        if modText:find("Level of", 1, true) or modText:find("Grants Skill", 1, true) or modText:find("Socketed", 1, true) then
            needsSkills = true
        end
        if not needsEhp and (
            modText:find("Life", 1, true) or modText:find("Energy Shield", 1, true)
            or modText:find("Armour", 1, true) or modText:find("Evasion", 1, true)
            or modText:find("Resistance", 1, true) or modText:find("Deflect", 1, true)
            or modText:find("Block", 1, true) or modText:find("Spirit", 1, true)
            or modText:find("Damage taken", 1, true) or modText:find("Recoup", 1, true)
            or modText:find("Strength", 1, true) or modText:find("Dexterity", 1, true)
            or modText:find("Intelligence", 1, true) or modText:find("Attributes", 1, true)
        ) then
            needsEhp = true
        end
    end
    return needsEhp, needsSkills
end

local function make_craft_evaluator(b, simItem, slotName, useSyntheticJewel, baseDps, baseEhp, origItemState)
    local cFunc = ARC_BRIDGE.state.calcFunc
    local canEval = (cFunc ~= nil) and (slotName ~= nil or useSyntheticJewel)
    local origLen = #(simItem.explicitModLines or {})

    -- Keep `requirementsItems = false` and `skills = false` ALWAYS when swapping `repItem`!
    -- `nodeAlloc = true` + `requirementsGems = true` + selective `skipEHP` safely accelerates item crafting without skipping item mods.
    local fastOff = { nodeAlloc = true, requirementsItems = false, requirementsGems = true, skills = false, skipEHP = true }
    local fastDef = { nodeAlloc = true, requirementsItems = false, requirementsGems = true, skills = false, skipEHP = false }

    local function reset_sim_scalars()
        simItem.spiritValue = origItemState.spiritValue
        simItem.charmLimit = origItemState.charmLimit
        simItem.quality = origItemState.quality
        simItem.craftedQuality = origItemState.craftedQuality
        simItem.activeBondedState = nil
    end

    local function run_calc_sim(needsEhp)
        if not canEval then return nil end
        if useSyntheticJewel then
            local node = { id = 9999999, type = "Normal", allocMode = 0, modList = simItem.modList or {} }
            local okC, out = pcall(cFunc, { addNodes = { [node] = true } }, false, nil, not needsEhp)
            return okC and out or nil
        else
            local fastOpts = needsEhp and fastDef or fastOff
            local okC, out = pcall(cFunc, { repSlotName = slotName, repItem = simItem }, false, fastOpts)
            return okC and out or nil
        end
    end

    local function score_output(out, skipEhpUsed)
        if not out then return 0, 0, 0 end
        local newDps = safe_num(out.CombinedDPS, safe_num(out.TotalDPS, 0))
        if newDps <= 0 then newDps = safe_num(out.TotalDPS, 0) end
        local dDps = (baseDps > 0.001) and compute_pct_delta(baseDps, newDps) or 0
        local dEhp = 0
        if not skipEhpUsed then
            local newEhp = safe_max_hit(out.TotalEHP)
            dEhp = (baseEhp > 0.001) and compute_pct_delta(baseEhp, newEhp) or 0
        end
        local dScore = (baseDps > 0.001) and (dDps + 0.35 * dEhp) or dEhp
        return safe_num(dDps, 0), safe_num(dEhp, 0), safe_num(dScore, 0)
    end

    local function eval_parsed(parsedEntry, targetListField, modTags, modText)
        if not canEval or not parsedEntry or not parsedEntry.parseable then
            return 0, 0, 0
        end
        local needsEhp = classify_mod_eval_flags(modTags, modText or parsedEntry.resolvedText)
        if baseDps <= 0.001 then needsEhp = true end
        local list = (targetListField and simItem[targetListField]) or simItem.explicitModLines
        local prevLen = #list
        for _, ml in ipairs(parsedEntry.lines) do
            list[#list + 1] = ml
        end
        reset_sim_scalars()
        local okB = pcall(function() simItem:BuildModList() end)
        local out = okB and run_calc_sim(needsEhp) or nil
        for k = #list, prevLen + 1, -1 do
            list[k] = nil
        end
        reset_sim_scalars()
        return score_output(out, not needsEhp)
    end

    local function eval_disabled_indices(indices)
        if not canEval or not indices or #indices == 0 then
            return 0, 0, 0
        end
        local saved = {}
        for _, idx in ipairs(indices) do
            local ml = simItem.explicitModLines[idx]
            if ml then
                saved[idx] = ml.disabled
                ml.disabled = true
            end
        end
        reset_sim_scalars()
        local okB = pcall(function() simItem:BuildModList() end)
        local out = okB and run_calc_sim(true) or nil
        for idx, origDis in pairs(saved) do
            if simItem.explicitModLines[idx] then
                simItem.explicitModLines[idx].disabled = origDis
            end
        end
        reset_sim_scalars()
        pcall(function() simItem:BuildModList() end)
        return score_output(out, false)
    end

    local function eval_boss_parsed(parsedEntry, bossRepSlot, baseBossDps)
        if not canEval or useSyntheticJewel or not ARC_BRIDGE.state.bossProfile or not baseBossDps or baseBossDps <= 0.001 then
            return nil
        end
        if not parsedEntry or not parsedEntry.parseable then return nil end
        local list = simItem.explicitModLines
        for _, ml in ipairs(parsedEntry.lines) do
            list[#list + 1] = ml
        end
        reset_sim_scalars()
        local okB = pcall(function() simItem:BuildModList() end)
        local bEval = okB and eval_boss_skill(b, { repSlotName = bossRepSlot, repItem = simItem }) or nil
        for k = #list, origLen + 1, -1 do
            list[k] = nil
        end
        reset_sim_scalars()
        if bEval and bEval.dps then
            return compute_pct_delta(baseBossDps, bEval.dps)
        end
        return nil
    end

    return {
        canEval = canEval,
        evalParsed = eval_parsed,
        evalDisabled = eval_disabled_indices,
        evalBoss = eval_boss_parsed,
        resetSim = function()
            reset_sim_scalars()
            pcall(function() simItem:BuildModList() end)
        end,
    }
end

local function evaluate_group_tiers(grp, evaluator, baseM, tClockStart, budgetSec)
    local tiers = grp.tiers
    if #tiers == 0 then return false end
    local topTier = tiers[#tiers]
    local parsedTop = get_parsed_craft_mod(topTier.modId, topTier._modData)
    local topD, topE, topS = evaluator.evalParsed(
        parsedTop,
        grp.pool == "corrupted" and "enchantModLines" or nil,
        grp.modTags,
        topTier.text
    )
    topTier.deltaDpsPct = round_n(topD, 2)
    topTier.deltaEhpPct = round_n(topE, 2)
    topTier.deltaScore = round_n(topS, 2)

    local topMag = (topTier._mag and topTier._mag > 0) and topTier._mag or (parsedTop.midMagnitude or 1.0)
    local doTwoPoint = (#tiers >= 2)
        and (is_res_near_cap_group(grp.group, grp.modTags, baseM) or is_crit_near_cap_group(grp.group, baseM))
        and ((os.clock() - tClockStart) < budgetSec)

    if doTwoPoint then
        local botTier = tiers[1]
        local parsedBot = get_parsed_craft_mod(botTier.modId, botTier._modData)
        local botD, botE, botS = evaluator.evalParsed(
            parsedBot,
            grp.pool == "corrupted" and "enchantModLines" or nil,
            grp.modTags,
            botTier.text
        )
        botTier.deltaDpsPct = round_n(botD, 2)
        botTier.deltaEhpPct = round_n(botE, 2)
        botTier.deltaScore = round_n(botS, 2)
        local botMag = (botTier._mag and botTier._mag > 0) and botTier._mag or (parsedBot.midMagnitude or 0)
        local span = topMag - botMag
        for i = 2, #tiers - 1 do
            local t = tiers[i]
            local tMag = t._mag or 0
            local alpha = (span > 0.0001) and ((tMag - botMag) / span) or 0.5
            if alpha < 0 then alpha = 0 elseif alpha > 1 then alpha = 1 end
            t.deltaDpsPct = round_n(botD + alpha * (topD - botD), 2)
            t.deltaEhpPct = round_n(botE + alpha * (topE - botE), 2)
            t.deltaScore = round_n(botS + alpha * (topS - botS), 2)
        end
    else
        for i = 1, #tiers - 1 do
            local t = tiers[i]
            local tMag = t._mag or 0
            local ratio = (topMag > 0.0001) and (tMag / topMag) or 1.0
            if ratio < 0 then ratio = 0 elseif ratio > 1.5 then ratio = 1.5 end
            t.deltaDpsPct = round_n(topD * ratio, 2)
            t.deltaEhpPct = round_n(topE * ratio, 2)
            t.deltaScore = round_n(topS * ratio, 2)
        end
    end

    grp.maxDeltaDpsPct = topTier.deltaDpsPct
    grp.maxDeltaEhpPct = topTier.deltaEhpPct
    grp.maxDeltaScore = topTier.deltaScore
    grp._evaluated = true
    return true
end

local function collect_pool_groups(item, modTable, poolName, effectiveTags, occupiedGroups, effectiveIlvl, whittleGroup, existingModTagsSet, extraFilter)
    local byGroup = {}
    local totalBaseTiersByGroup = {}

    for modId, mod in pairs(modTable or {}) do
        if type(mod) == "table" and type(mod[1]) == "string" and mod[1] ~= "" then
            local kind = mod.type
            if poolName == "corrupted" then
                kind = "Corrupted"
            end
            if (kind == "Prefix" or kind == "Suffix" or kind == "Corrupted") and (not extraFilter or extraFilter(modId, mod)) then
                if fast_spawn_weight(effectiveTags, mod) > 0 then
                    local gName = opt_str(mod.group) or modId
                    local gKey = kind .. "|" .. gName
                    totalBaseTiersByGroup[gKey] = (totalBaseTiersByGroup[gKey] or 0) + 1
                    local ml = safe_u32(mod.level)
                    local isOcc = (occupiedGroups[gName] == true)
                    local isWhittleOnly = false
                    if isOcc and whittleGroup ~= nil then
                        if type(whittleGroup) == "table" then
                            isWhittleOnly = (whittleGroup[gName] == true)
                        else
                            isWhittleOnly = (gName == whittleGroup)
                        end
                    end
                    if ml <= effectiveIlvl and (not isOcc or isWhittleOnly) then
                        local rec = byGroup[gKey]
                        if not rec then
                            local tagsList = collect_mod_tags_list(mod, nil)
                            local homog = false
                            local lordTag = nil
                            local bvName = nil
                            for _, mt in ipairs(tagsList) do
                                if not CRAFT_NON_HOMOG_TAGS[mt] and existingModTagsSet[mt] then
                                    homog = true
                                end
                                if CRAFT_LORD_BY_TAG[mt] then lordTag = CRAFT_LORD_BY_TAG[mt] end
                                if CRAFT_BLOODVIAL_BY_TAG[mt] then bvName = CRAFT_BLOODVIAL_BY_TAG[mt] end
                            end
                            rec = {
                                group = gName,
                                kind = kind,
                                pool = poolName,
                                label = gName,
                                modTags = tagsList,
                                homogenisingMatch = homog,
                                lordTag = lordTag,
                                bloodvial = bvName,
                                whittleOnly = isWhittleOnly,
                                tiers = {},
                            }
                            byGroup[gKey] = rec
                        end
                        rec.tiers[#rec.tiers + 1] = {
                            modId = modId,
                            affix = mod.affix or "",
                            text = mod_text_display(mod),
                            level = ml,
                            kind = kind,
                            group = gName,
                            modTags = collect_mod_tags_list(mod, nil),
                            deltaDpsPct = 0,
                            deltaEhpPct = 0,
                            deltaScore = 0,
                            weight = 1.0,
                            weightEstimated = true,
                            _mag = fast_mod_mid_magnitude(mod),
                            _modData = mod,
                        }
                    end
                end
            end
        end
    end

    local out = {}
    for gKey, rec in pairs(byGroup) do
        table.sort(rec.tiers, function(a, c)
            if a.level ~= c.level then return a.level < c.level end
            if a._mag ~= c._mag then return a._mag < c._mag end
            return a.modId < c.modId
        end)
        local totBase = math.max(#rec.tiers, totalBaseTiersByGroup[gKey] or #rec.tiers)
        local nT = #rec.tiers
        for i, t in ipairs(rec.tiers) do
            -- Rank T1 = best possible tier on base; if ilvl cuts off top tiers, offset accurately
            t.tierRank = math.max(1, totBase - i + 1)
            t.totalTiers = totBase
        end
        local top = rec.tiers[nT]
        rec.topModId = top.modId
        rec.topText = top.text
        rec.topLevel = top.level
        rec.topTierRank = top.tierRank
        rec.totalBaseTiers = totBase
        rec.eligibleTierCount = nT
        rec.label = top.text:gsub("%(%-?%d+%.?%d*%-%-?%d+%.?%d*%)", "#"):gsub("%d+%.?%d*", "#")
        out[#out + 1] = rec
    end
    return out
end

local function group_priority_score(grp)
    local sc = 0
    for _, mt in ipairs(grp.modTags or {}) do
        if mt == "damage" or mt == "physical_damage" or mt == "elemental_damage" or mt == "caster_damage" or mt == "gem" then
            sc = sc + 30
        elseif mt == "speed" or mt == "critical" or mt == "life" or mt == "energy_shield" or mt == "defences" then
            sc = sc + 20
        elseif mt == "resistance" or mt == "attribute" or mt == "mana" then
            sc = sc + 10
        end
    end
    if grp.homogenisingMatch then sc = sc + 5 end
    return sc
end

local function compute_essences_full(b, item, rarity, occupiedGroups, existingMods, evaluator, whittlingTarget, tClockStart, budgetSec)
    local out = {}
    local bestActions = {}
    if not b.data or not b.data.essences then return out, bestActions end
    if rarity ~= "MAGIC" and rarity ~= "RARE" then return out, bestActions end
    local itemKey = resolve_essence_item_key(item)
    if not itemKey then return out, bestActions end

    -- For Rare items, compute average removal loss across removable (non-fractured, non-bloodmarked) mods (<=6 probes)
    local avgRemD, avgRemE, avgRemS = 0, 0, 0
    local fracturedGroups = {}
    local removableCount = 0
    if rarity == "RARE" then
        local remD, remE, remS = 0, 0, 0
        for _, em in ipairs(existingMods) do
            if em.fractured or em.bloodmarked then
                if em.group ~= "" then fracturedGroups[em.group] = true end
            elseif em.simLineIndices and #em.simLineIndices > 0 and removableCount < 6 then
                if (os.clock() - tClockStart) >= budgetSec then break end
                local d, e, s
                local cachedRem = whittlingTarget and whittlingTarget._remByMod and whittlingTarget._remByMod[em]
                if cachedRem then
                    d, e, s = cachedRem.d, cachedRem.e, cachedRem.s
                else
                    d, e, s = evaluator.evalDisabled(em.simLineIndices)
                end
                remD = remD + d
                remE = remE + e
                remS = remS + s
                removableCount = removableCount + 1
            end
        end
        if removableCount > 0 then
            avgRemD = remD / removableCount
            avgRemE = remE / removableCount
            avgRemS = remS / removableCount
        end
    end

    local candidates = {}
    for _, ess in pairs(b.data.essences) do
        if type(ess) == "table" and type(ess.mods) == "table" then
            local modId = ess.mods[itemKey]
            if modId then
                local eName = ess.name or ""
                local isPerfectOrCorrupt = eName:find("^Perfect Essence") ~= nil
                    or (ess.tierLevel == 1 and not eName:find("^Lesser"))
                local useThis = (rarity == "MAGIC" and not isPerfectOrCorrupt)
                    or (rarity == "RARE" and isPerfectOrCorrupt)
                if useThis then
                    local modData = (item.affixes and item.affixes[modId])
                        or (b.data.itemMods and b.data.itemMods.Exclusive and b.data.itemMods.Exclusive[modId])
                    if modData and type(modData[1]) == "string" and modData[1] ~= "" then
                        local blocked = (rarity == "MAGIC" and modData.group and occupiedGroups[modData.group])
                            or (rarity == "RARE" and modData.group and fracturedGroups[modData.group])
                        if not blocked then
                            candidates[#candidates + 1] = { ess = ess, modId = modId, modData = modData }
                        end
                    end
                end
            end
        end
    end
    table.sort(candidates, function(a, c)
        if (a.ess.tierLevel or 0) ~= (c.ess.tierLevel or 0) then
            return (a.ess.tierLevel or 0) > (c.ess.tierLevel or 0)
        end
        return (a.ess.name or "") < (c.ess.name or "")
    end)

    for _, cand in ipairs(candidates) do
        if (os.clock() - tClockStart) >= budgetSec then break end
        local expanded = expand_essence_placeholder(cand.modId, cand.modData, item)
        local addD, addE, addS = 0, 0, 0
        local dispText = mod_text_display(cand.modData)
        if expanded then
            local sumD, sumE, sumS = 0, 0, 0
            local nExp = 0
            for _, linesArr in ipairs(expanded) do
                local pe = get_parsed_craft_mod(cand.modId .. "#" .. table.concat(linesArr, "|"), cand.modData, linesArr)
                local d, e, s = evaluator.evalParsed(pe)
                sumD = sumD + d; sumE = sumE + e; sumS = sumS + s
                nExp = nExp + 1
            end
            if nExp > 0 then
                addD, addE, addS = sumD / nExp, sumE / nExp, sumS / nExp
                if #expanded == 1 then dispText = expanded[1][1] end
            end
        else
            local pe = get_parsed_craft_mod(cand.modId, cand.modData)
            addD, addE, addS = evaluator.evalParsed(pe)
        end

        local netD = addD + ((rarity == "RARE") and avgRemD or 0)
        local netE = addE + ((rarity == "RARE") and avgRemE or 0)
        local netS = addS + ((rarity == "RARE") and avgRemS or 0)
        out[#out + 1] = {
            name = cand.ess.name,
            essenceType = cand.ess.type or "",
            tierLevel = safe_u32(cand.ess.tierLevel),
            modId = cand.modId,
            modText = dispText,
            kind = cand.modData.type or "Explicit",
            addDpsPct = round_n(addD, 2),
            addEhpPct = round_n(addE, 2),
            evDpsPct = round_n(netD, 2),
            evEhpPct = round_n(netE, 2),
            evScore = round_n(netS, 2),
            deterministic = (rarity == "MAGIC"),
        }
    end

    table.sort(out, function(a, c)
        if a.evScore ~= c.evScore then return a.evScore > c.evScore end
        return a.name < c.name
    end)

    for k = 1, math.min(2, #out) do
        local e = out[k]
        if e.evScore > 0.05 then
            bestActions[#bestActions + 1] = {
                id = "essence_" .. e.name:lower():gsub("[^a-z0-9]+", "_"),
                name = e.name,
                category = "essence",
                currencyItems = { e.name },
                minLevel = e.tierLevel,
                poolSize = 1,
                evDpsPct = e.evDpsPct,
                evEhpPct = e.evEhpPct,
                evScore = e.evScore,
                hitChancePct = (e.evScore >= 1.0) and 100.0 or 0.0,
                bigHitChancePct = (e.evScore >= 3.0) and 100.0 or 0.0,
                brickWarning = (rarity == "RARE" and (avgRemD < -3.0 or avgRemE < -3.0)),
                warning = (rarity == "RARE") and "Removes 1 random non-fractured modifier" or nil,
                topHits = {
                    {
                        group = e.essenceType,
                        modId = e.modId,
                        kind = e.kind,
                        text = e.modText,
                        level = e.tierLevel,
                        deltaDpsPct = e.addDpsPct,
                        deltaEhpPct = e.addEhpPct,
                        deltaScore = e.evScore,
                        oddsPct = 100.0,
                    },
                },
            }
        end
    end
    return out, bestActions
end

local function compute_emotions_full(b, item, occupiedGroups, evaluator, tClockStart, budgetSec, openPrefixes, openSuffixes, effectiveIlvl)
    local out = {}
    local bestActions = {}
    if not b.data or not b.data.emotions or not b.data.itemMods or not b.data.itemMods.Jewel then
        return out, bestActions
    end
    local availP = openPrefixes or 0
    local availS = openSuffixes or 0
    if (availP + availS) <= 0 then return out, bestActions end
    local ilvlCap = effectiveIlvl or 100
    local radiusJewel = not not (item.base.subType and item.base.subType:match("Radius"))
    local baseColour = nil
    for _, col in ipairs({ "Ruby", "Emerald", "Sapphire", "Diamond" }) do
        if item.baseName and item.baseName:match(col) then
            baseColour = col
            break
        end
    end
    if not baseColour then return out, bestActions end

    local list = {}
    for _, emo in pairs(b.data.emotions) do
        if type(emo) == "table" and emo.radiusJewel == radiusJewel and safe_u32(emo.tierLevel) <= ilvlCap then
            for kind, modId in pairs((emo.mods and emo.mods[baseColour]) or {}) do
                local slotOpen = (kind == "Prefix" and availP > 0) or (kind == "Suffix" and availS > 0)
                local modData = slotOpen and b.data.itemMods.Jewel[modId] or nil
                if modData and safe_u32(modData.level) <= ilvlCap and (not modData.group or not occupiedGroups[modData.group]) then
                    list[#list + 1] = { emo = emo, kind = kind, modId = modId, modData = modData }
                end
            end
        end
    end
    table.sort(list, function(a, c) return (a.emo.name or "") < (c.emo.name or "") end)

    for _, itemE in ipairs(list) do
        if (os.clock() - tClockStart) >= budgetSec then break end
        local pe = get_parsed_craft_mod(itemE.modId, itemE.modData)
        local d, e, s = evaluator.evalParsed(pe)
        out[#out + 1] = {
            name = itemE.emo.name,
            kind = itemE.kind,
            tierLevel = safe_u32(itemE.emo.tierLevel),
            modId = itemE.modId,
            modText = mod_text_display(itemE.modData),
            deltaDpsPct = round_n(d, 2),
            deltaEhpPct = round_n(e, 2),
            deltaScore = round_n(s, 2),
        }
    end
    table.sort(out, function(a, c)
        if a.deltaScore ~= c.deltaScore then return a.deltaScore > c.deltaScore end
        return a.name < c.name
    end)
    if out[1] and out[1].deltaScore > 0.05 then
        local top = out[1]
        bestActions[#bestActions + 1] = {
            id = "emotion_" .. top.name:lower():gsub("[^a-z0-9]+", "_"),
            name = top.name,
            category = "emotion",
            currencyItems = { top.name },
            minLevel = top.tierLevel,
            poolSize = 1,
            evDpsPct = top.deltaDpsPct,
            evEhpPct = top.deltaEhpPct,
            evScore = top.deltaScore,
            hitChancePct = (top.deltaScore >= 1.0) and 100.0 or 0.0,
            bigHitChancePct = (top.deltaScore >= 3.0) and 100.0 or 0.0,
            brickWarning = false,
            warning = nil,
            topHits = {
                {
                    group = "Emotion",
                    modId = top.modId,
                    kind = top.kind,
                    text = top.modText,
                    level = top.tierLevel,
                    deltaDpsPct = top.deltaDpsPct,
                    deltaEhpPct = top.deltaEhpPct,
                    deltaScore = top.deltaScore,
                    oddsPct = 100.0,
                },
            },
        }
    end
    return out, bestActions
end

local function serialize_craft_group(grp, totalPoolWeight)
    local tiersOut = {}
    for _, t in ipairs(grp.tiers) do
        local odds = (totalPoolWeight > 0) and round_n((t.weight / totalPoolWeight) * 100.0, 2) or 0
        tiersOut[#tiersOut + 1] = {
            modId = t.modId,
            affix = t.affix,
            text = t.text,
            level = t.level,
            tierRank = t.tierRank,
            totalTiers = t.totalTiers,
            weight = round_n(t.weight, 2),
            weightEstimated = t.weightEstimated == true,
            oddsPct = odds,
            deltaDpsPct = t.deltaDpsPct,
            deltaEhpPct = t.deltaEhpPct,
            deltaBossDpsPct = t.deltaBossDpsPct,
            deltaScore = t.deltaScore,
            modTags = t.modTags,
        }
    end
    return {
        group = grp.group,
        kind = grp.kind,
        pool = grp.pool,
        label = grp.label,
        topModId = grp.topModId,
        topText = grp.topText,
        topLevel = grp.topLevel,
        topTierRank = grp.topTierRank,
        totalBaseTiers = grp.totalBaseTiers,
        eligibleTierCount = grp.eligibleTierCount,
        groupWeight = round_n(grp.groupWeight or 0, 2),
        oddsPct = (totalPoolWeight > 0) and round_n(((grp.groupWeight or 0) / totalPoolWeight) * 100.0, 2) or 0,
        maxDeltaDpsPct = round_n(grp.maxDeltaDpsPct or 0, 2),
        maxDeltaEhpPct = round_n(grp.maxDeltaEhpPct or 0, 2),
        maxDeltaBossDpsPct = grp.maxDeltaBossDpsPct,
        maxDeltaScore = round_n(grp.maxDeltaScore or 0, 2),
        homogenisingMatch = grp.homogenisingMatch == true,
        canExalt = grp.canExalt == true,
        modTags = grp.modTags,
        lordTag = grp.lordTag,
        bloodvial = grp.bloodvial,
        tiers = tiersOut,
    }
end

function ARC_BRIDGE.analyze_craft(req)
    local t0 = GetTime()
    local tClockStart = os.clock()
    req = type(req) == "table" and req or {}
    local rawText = opt_str(req.rawText)
    if not rawText then
        return { ok = false, craftable = false, error = "Empty item text" }
    end
    local mode = (opt_str(req.mode) or "quick"):lower()
    if mode ~= "full" then mode = "quick" end
    local budgetSec = (mode == "full") and 0.150 or 0.065

    local b = __mainObject__.main.modes["BUILD"]
    if not b then
        return { ok = false, craftable = false, error = "PoB2 build state not initialized" }
    end
    if not ARC_BRIDGE.state.calcFunc then
        refresh_warm_calculators()
    end

    local okParse, item = pcall(function() return new("Item"):Item(rawText) end)
    if not okParse or not item or not item.base then
        return { ok = false, craftable = false, error = "Unable to parse PoE 2 item text" }
    end

    local rarity = (item.rarity or "NORMAL"):upper()
    local baseName = item.baseName or ""
    local baseType = (item.base and item.base.type) or item.type or ""
    local subType = (item.base and item.base.subType) or ""
    local itemLevel = safe_u32(item.itemLevel)
    local effectiveIlvl = (itemLevel > 0) and itemLevel or 1
    local corrupted = (item.corrupted == true)
    local doubleCorrupted = (item.doubleCorrupted == true)
    local sanctified = (item.sanctified == true)
    local mirrored = (item.mirrored == true)
    local desecrated = (item.desecrated == true)

    local slotName, useSyntheticJewel = resolve_craft_slot(b, item, req.slotName)
    local weightsOverlay = load_craft_weights_overlay(false)

    -- Stage 0: Resolve existing explicit affixes across all 4 tables
    local existingMods, unrevP, unrevS, inferredAffixes = resolve_existing_affixes(b, item, rawText, effectiveIlvl)
    local hasUnrevealedDesecrated = (unrevP + unrevS) > 0
    if hasUnrevealedDesecrated then desecrated = true end

    local hasFractured = false
    local hasBloodmarked = false
    local prefixCount = unrevP
    local suffixCount = unrevS
    local occupiedGroups = {}
    local existingModTagsSet = {}
    local existingModTagsList = {}
    local effectiveTags = {}
    local lockoutTagsSet = {}
    local lockoutTagsList = {}

    for k, v in pairs(item.base.tags or {}) do
        -- v7.0.9: Strip Breach Genesis Tree tags (`genesis_tree_*`) from normal orb crafting pools
        -- so normal Rings/Belts never report Genesis Tree caster/minion mods (+1 Spell on Ring, flat ES on Belt)!
        if v and not (type(k) == "string" and k:match("^genesis_tree_")) then
            effectiveTags[k] = true
            if type(k) == "string" and k:match("^no_") then
                lockoutTagsSet[k] = true
            end
        end
    end

    for _, em in ipairs(existingMods) do
        if em.fractured then hasFractured = true end
        if em.bloodmarked then hasBloodmarked = true; hasFractured = true end
        if em.desecrated then desecrated = true end
        if em.kind == "Prefix" then prefixCount = prefixCount + 1
        elseif em.kind == "Suffix" then suffixCount = suffixCount + 1 end
        if em.group ~= "" then occupiedGroups[em.group] = true end
        for _, mt in ipairs(em.modTags or {}) do
            if not CRAFT_NON_HOMOG_TAGS[mt] and not existingModTagsSet[mt] then
                existingModTagsSet[mt] = true
                existingModTagsList[#existingModTagsList + 1] = mt
            end
        end
        -- CRITICAL CASTER LOCKOUT: merge mod.tags (e.g. no_fire_spell_mods) into effectiveTags!
        for _, gt in ipairs(em.grantedTags or {}) do
            effectiveTags[gt] = true
            if gt:match("^no_") then
                lockoutTagsSet[gt] = true
            end
        end
    end
    table.sort(existingModTagsList)
    for lt in pairs(lockoutTagsSet) do lockoutTagsList[#lockoutTagsList + 1] = lt end
    table.sort(lockoutTagsList)

    -- Determine max Prefixes / Suffixes
    local isFlaskOrCharm = (baseType == "Flask" or baseType == "Charm")
    local isJewel = (baseType == "Jewel")
    local maxPrefixes, maxSuffixes = 3, 3
    if isFlaskOrCharm or rarity == "MAGIC" then
        maxPrefixes, maxSuffixes = 1, 1
    elseif isJewel then
        maxPrefixes, maxSuffixes = 2, 2
    end

    local openPrefixes = math.max(0, maxPrefixes - prefixCount)
    local openSuffixes = math.max(0, maxSuffixes - suffixCount)
    if rarity == "UNIQUE" or rarity == "RELIC" then
        openPrefixes, openSuffixes = 0, 0
    end

    -- Edge-case lock checks
    local craftable = true
    local lockReason = nil
    if mirrored then
        craftable = false
        lockReason = "Mirrored — item cannot be modified"
    elseif sanctified then
        craftable = false
        lockReason = "Sanctified — all crafting and corruption locked"
    elseif corrupted or doubleCorrupted then
        craftable = false
        lockReason = doubleCorrupted
            and "Twice Corrupted — standard crafting locked (corrupted socketed runes only)"
            or "Corrupted — standard crafting locked (corrupted socketed runes only)"
    elseif rarity == "UNIQUE" or rarity == "RELIC" then
        craftable = false
        lockReason = "Unique item — standard affix crafting locked (Vaal Corruption outcomes available)"
    end

    -- Clone hovered item ONCE for in-place BuildModList() simulation
    local simItem = item
    local origItemState = {
        spiritValue = simItem.spiritValue,
        charmLimit = simItem.charmLimit,
        quality = simItem.quality,
        craftedQuality = simItem.craftedQuality,
    }

    local baseOut = nil
    if ARC_BRIDGE.state.calcFunc then
        if useSyntheticJewel then
            local node = { id = 9999999, type = "Normal", allocMode = 0, modList = simItem.modList or {} }
            local okB, bo = pcall(ARC_BRIDGE.state.calcFunc, { addNodes = { [node] = true } }, false)
            if okB then baseOut = bo end
        elseif slotName then
            -- Seed calcFunc's reusable fastEnv for this (slotName, simItem) with full items+skills+EHP once!
            -- Keep nodeAlloc = false on seed so fastEnv.grantedPassives wipes cleanly (prevents anointed Amulet leaks!).
            local seedOpts = { nodeAlloc = false, requirementsItems = false, requirementsGems = true, skills = false, skipEHP = false }
            local okB, bo = pcall(ARC_BRIDGE.state.calcFunc, { repSlotName = slotName, repItem = simItem }, false, seedOpts)
            if okB then baseOut = bo end
        end
    end
    baseOut = baseOut or ARC_BRIDGE.state.calcBase or {}
    local baseM = extract_output_metrics(baseOut, false)
    -- Keep unrounded baseDps & baseEhp matching score_output(out) so unchanged stats yield exact 0.00% (zero rounding jitter!)
    local baseDps = safe_num(baseOut.CombinedDPS, safe_num(baseOut.TotalDPS, 0))
    if baseDps <= 0 then baseDps = safe_num(baseOut.TotalDPS, 0) end
    local baseEhp = safe_max_hit(baseOut.TotalEHP)

    local bossRepSlot, shouldEvalBoss = nil, false
    if slotName then
        bossRepSlot, shouldEvalBoss = resolve_boss_rep_slot(b, slotName, ARC_BRIDGE.state.bossSkillIndex)
    end
    local evaluator = make_craft_evaluator(b, simItem, slotName, useSyntheticJewel, baseDps, baseEhp, origItemState)

    -- Serialize clean existingMods output
    local existingModsOut = {}
    for _, em in ipairs(existingMods) do
        existingModsOut[#existingModsOut + 1] = {
            kind = em.kind,
            modId = em.modId,
            affix = em.affix,
            text = em.text,
            group = em.group,
            level = em.level,
            tier = em.tier,
            sourceTable = em.sourceTable,
            fractured = em.fractured,
            desecrated = em.desecrated,
            bloodmarked = em.bloodmarked,
            inferred = em.inferred,
            modTags = em.modTags,
            grantedTags = em.grantedTags,
        }
    end

    -- Helper for Vaal Corrupted implicit outcomes (used by Uniques AND full mode)
    local corruptedPoolOut = {}
    local budgetCapped = false
    local evaluatedGroupsCount = 0

    local function build_corrupted_outcomes(evalImpact)
        if corrupted or sanctified or mirrored or isFlaskOrCharm then return {} end
        local cGroups = collect_pool_groups(item, b.data.itemMods.Corruption, "corrupted", effectiveTags, {}, 999, nil, existingModTagsSet, nil)
        apply_pool_weights(cGroups, weightsOverlay)
        local cTotalW = 0
        for _, g in ipairs(cGroups) do cTotalW = cTotalW + (g.groupWeight or 0) end
        if evalImpact then
            local tCorrStart = os.clock()
            local corrBudgetSec = 0.035
            local minCorrGuaranteed = math.min(4, #cGroups)
            local corrEvalCount = 0
            for _, g in ipairs(cGroups) do
                if corrEvalCount >= minCorrGuaranteed and (os.clock() - tCorrStart) >= corrBudgetSec then
                    budgetCapped = true
                    break
                end
                evaluate_group_tiers(g, evaluator, baseM, tCorrStart, corrBudgetSec)
                evaluatedGroupsCount = evaluatedGroupsCount + 1
                corrEvalCount = corrEvalCount + 1
            end
        end
        table.sort(cGroups, function(a, c)
            if (a.maxDeltaScore or 0) ~= (c.maxDeltaScore or 0) then
                return (a.maxDeltaScore or 0) > (c.maxDeltaScore or 0)
            end
            return a.topText < c.topText
        end)
        local res = {}
        for _, g in ipairs(cGroups) do
            res[#res + 1] = serialize_craft_group(g, cTotalW)
        end
        return res
    end

    -- Early return for locked / Unique items (zero wasted work, clean metadata!)
    if not craftable then
        if (rarity == "UNIQUE" or rarity == "RELIC") and not corrupted and not sanctified and not mirrored then
            corruptedPoolOut = build_corrupted_outcomes(mode == "full")
        end
        return {
            ok = true,
            mode = mode,
            craftable = false,
            lockReason = lockReason,
            slotName = slotName,
            baseName = baseName,
            baseType = baseType,
            subType = subType,
            rarity = rarity,
            itemLevel = itemLevel,
            corrupted = corrupted,
            doubleCorrupted = doubleCorrupted,
            sanctified = sanctified,
            mirrored = mirrored,
            desecrated = desecrated,
            hasUnrevealedDesecrated = hasUnrevealedDesecrated,
            hasFractured = hasFractured,
            hasBloodmarked = hasBloodmarked,
            inferredAffixes = inferredAffixes,
            maxPrefixes = maxPrefixes,
            maxSuffixes = maxSuffixes,
            prefixCount = prefixCount,
            suffixCount = suffixCount,
            openPrefixes = openPrefixes,
            openSuffixes = openSuffixes,
            existingModTags = existingModTagsList,
            lockoutTags = lockoutTagsList,
            existingMods = existingModsOut,
            whittlingTarget = nil,
            ilvlBreakpoints = {},
            weightMode = (weightsOverlay.count > 0) and "weighted" or "estimated_pool",
            weightSource = weightsOverlay.source,
            budgetCapped = budgetCapped,
            evaluatedGroups = evaluatedGroupsCount,
            baseDps = round_n(baseDps, 1),
            baseEhp = round_n(baseEhp, 1),
            actions = {},
            groups = {},
            essences = {},
            bloodvials = {},
            emotions = {},
            corruptedPool = corruptedPoolOut,
            elapsedMs = safe_u32(GetTime() - t0),
            cached = false,
        }
    end

    -- Compute ilvl breakpoints (top 5 unlocks in (ilvl, ilvl+4])
    local ilvlBreakpoints = compute_ilvl_breakpoints(item, effectiveTags, occupiedGroups, itemLevel)

    -- Determine Omen of Whittling target (lowest-level non-fractured, non-bloodmarked explicit mod on Rare)
    local whittlingTarget = nil
    local whittlingTargetOut = nil
    if rarity == "RARE" then
        local minLvl = 1e9
        local tied = {}
        for _, em in ipairs(existingMods) do
            if not em.fractured and not em.bloodmarked then
                local ml = safe_u32(em.level)
                if ml < minLvl then
                    minLvl = ml
                    tied = { em }
                elseif ml == minLvl then
                    tied[#tied + 1] = em
                end
            end
        end
        if #tied > 0 then
            local remDSum, remESum, remSSum = 0, 0, 0
            local evalCnt = 0
            local whittleGroupsSet = {}
            local whittleKindsSet = {}
            local tiedCandidates = {}
            local remByMod = {}
            for _, tm in ipairs(tied) do
                local d, e, s = evaluator.evalDisabled(tm.simLineIndices)
                remDSum = remDSum + d
                remESum = remESum + e
                remSSum = remSSum + s
                evalCnt = evalCnt + 1
                if tm.group and tm.group ~= "" then whittleGroupsSet[tm.group] = true end
                if tm.kind and tm.kind ~= "" then whittleKindsSet[tm.kind] = true end
                remByMod[tm] = { d = d, e = e, s = s }
                tiedCandidates[#tiedCandidates + 1] = {
                    mod = tm,
                    kind = tm.kind,
                    group = tm.group,
                    remD = d,
                    remE = e,
                    remS = s,
                }
            end
            local avgRemD = (evalCnt > 0) and (remDSum / evalCnt) or 0
            local avgRemE = (evalCnt > 0) and (remESum / evalCnt) or 0
            local avgRemS = (evalCnt > 0) and (remSSum / evalCnt) or 0
            local dpsLoss = math.max(0, -avgRemD)
            local ehpLoss = math.max(0, -avgRemE)
            local scoreLoss = math.max(0, -avgRemS)
            local brick = (dpsLoss > 3.0) or (ehpLoss > 3.0)
            local primaryT = tied[1]
            local brickReason = nil
            if brick then
                if #tied > 1 then
                    brickReason = string.format("Erasing '%s' loses %.1f%% DPS / %.1f%% eHP (tied across %d lowest-level mods)", primaryT.text, dpsLoss, ehpLoss, #tied)
                else
                    brickReason = string.format("Erasing '%s' loses %.1f%% DPS / %.1f%% eHP", primaryT.text, dpsLoss, ehpLoss)
                end
            elseif #tied > 1 then
                brickReason = string.format("Randomly targets '%s' (tied across %d lowest-level mods)", primaryT.text, #tied)
            end
            whittlingTarget = {
                _refMod = primaryT,
                _remD = avgRemD,
                _remE = avgRemE,
                _remS = avgRemS,
                _remByMod = remByMod,
                kind = primaryT.kind,
                group = primaryT.group,
                groupsSet = whittleGroupsSet,
                kindsSet = whittleKindsSet,
                tiedCandidates = tiedCandidates,
                brickWarning = brick,
                brickReason = brickReason,
            }
            whittlingTargetOut = {
                modId = primaryT.modId,
                name = (primaryT.affix ~= "" and primaryT.affix) or primaryT.text,
                text = primaryT.text,
                kind = primaryT.kind,
                level = primaryT.level,
                group = primaryT.group,
                dpsLossPct = round_n(dpsLoss, 2),
                ehpLossPct = round_n(ehpLoss, 2),
                scoreLoss = round_n(scoreLoss, 2),
                brickWarning = brick,
                brickReason = brickReason,
                tiedCount = #tied,
            }
        end
    end

    -- Stage 1: Build normal rollable groups (Respecting open P/S, Regal expansion, & Whittling replacement including mixed-kind ties!)
    local postWhittleOpenP = openPrefixes + ((whittlingTarget and whittlingTarget.kindsSet and whittlingTarget.kindsSet["Prefix"]) and 1 or 0)
    local postWhittleOpenS = openSuffixes + ((whittlingTarget and whittlingTarget.kindsSet and whittlingTarget.kindsSet["Suffix"]) and 1 or 0)
    local canRegal = (rarity == "MAGIC" and not isFlaskOrCharm)

    local rawNormalGroups = collect_pool_groups(
        item,
        item.affixes,
        "normal",
        effectiveTags,
        occupiedGroups,
        effectiveIlvl,
        whittlingTarget and whittlingTarget.groupsSet or nil,
        existingModTagsSet,
        nil
    )

    local normalGroups = {}
    for _, grp in ipairs(rawNormalGroups) do
        local canExalt = (not grp.whittleOnly) and (
            (grp.kind == "Prefix" and openPrefixes > 0)
            or (grp.kind == "Suffix" and openSuffixes > 0)
        )
        local canWhittle = (whittlingTarget ~= nil) and (
            (grp.kind == "Prefix" and postWhittleOpenP > 0)
            or (grp.kind == "Suffix" and postWhittleOpenS > 0)
        )
        local canUseRegal = canRegal and (not grp.whittleOnly)
        if canExalt or canWhittle or canUseRegal then
            grp.canExalt = canExalt
            grp.canWhittle = canWhittle
            grp.canRegal = canUseRegal
            grp._prio = group_priority_score(grp)
            normalGroups[#normalGroups + 1] = grp
        end
    end

    table.sort(normalGroups, function(a, c)
        if a._prio ~= c._prio then return a._prio > c._prio end
        return a.group < c.group
    end)

    local weightMode = apply_pool_weights(normalGroups, weightsOverlay)

    -- Evaluate normal groups with direct PoB2 calcFunc + wall-clock budget slices
    -- Measure eval budget from Stage 1 start (never starve normalGroups if Stage 0 warmed caches!)
    -- and always guarantee at least min(16, #normalGroups) groups evaluated so slow CPUs never emit 0% EV.
    local tEvalStart = os.clock()
    local normalBudgetSec = (mode == "full") and 0.140 or 0.085
    local minGuaranteedGroups = math.min(#normalGroups, 16)
    local normalBudgetCapped = false
    for _, grp in ipairs(normalGroups) do
        if evaluatedGroupsCount >= minGuaranteedGroups and (os.clock() - tEvalStart) >= normalBudgetSec then
            budgetCapped = true
            normalBudgetCapped = true
            break
        end
        evaluate_group_tiers(grp, evaluator, baseM, tEvalStart, normalBudgetSec)
        evaluatedGroupsCount = evaluatedGroupsCount + 1
    end

    -- Collect Desecrated-exclusive pool (ModVeiled.lua) when eligible
    local canDesecrate = (not isFlaskOrCharm)
        and (rarity == "RARE")
        and (not desecrated or hasUnrevealedDesecrated)
        and (hasUnrevealedDesecrated or (openPrefixes + openSuffixes) >= 1)
    local desecratedGroups = {}
    if canDesecrate and b.data.itemMods and b.data.itemMods.Desecrated then
        local allowP = (hasUnrevealedDesecrated and unrevP > 0) or (not hasUnrevealedDesecrated and openPrefixes > 0)
        local allowS = (hasUnrevealedDesecrated and unrevS > 0) or (not hasUnrevealedDesecrated and openSuffixes > 0)
        local rawDes = collect_pool_groups(
            item,
            b.data.itemMods.Desecrated,
            "desecrated",
            effectiveTags,
            occupiedGroups,
            effectiveIlvl,
            nil,
            existingModTagsSet,
            function(_, mod)
                if mod.type == "Prefix" then return allowP end
                if mod.type == "Suffix" then return allowS end
                return false
            end
        )
        local dm = apply_pool_weights(rawDes, weightsOverlay)
        if dm == "weighted" then weightMode = "weighted" end
        table.sort(rawDes, function(a, c)
            local pa, pc = group_priority_score(a), group_priority_score(c)
            if pa ~= pc then return pa > pc end
            return a.group < c.group
        end)
        -- Promote top group for each present Lord tag so Lord Omens (Liege/Sovereign/Blackblooded) always get evaluated!
        local desEvalOrder = {}
        local pickedDes = {}
        for _, lordName in ipairs({ "Amanamu", "Ulaman", "Kurgal" }) do
            for idxR, grp in ipairs(rawDes) do
                if not pickedDes[idxR] and grp.lordTag == lordName then
                    desEvalOrder[#desEvalOrder + 1] = grp
                    pickedDes[idxR] = true
                    break
                end
            end
        end
        for idxR, grp in ipairs(rawDes) do
            if not pickedDes[idxR] then
                desEvalOrder[#desEvalOrder + 1] = grp
            end
        end
        local tDesStart = os.clock()
        local desBudgetSec = (mode == "full") and 0.075 or 0.045
        local maxDesEval = (mode == "full") and math.min(12, #desEvalOrder) or math.min(6, #desEvalOrder)
        local minDesGuaranteed = math.min(4, #desEvalOrder)
        for idxD, grp in ipairs(desEvalOrder) do
            grp.canExalt = false
            if idxD <= minDesGuaranteed or (idxD <= maxDesEval and (os.clock() - tDesStart) < desBudgetSec) then
                evaluate_group_tiers(grp, evaluator, baseM, tDesStart, desBudgetSec)
                evaluatedGroupsCount = evaluatedGroupsCount + 1
            else
                budgetCapped = true
            end
            desecratedGroups[#desecratedGroups + 1] = grp
        end
    end

    -- Boss DPS delta on Top 5 winning normal groups (computed lazily ONLY when budget permits!)
    if ARC_BRIDGE.state.bossProfile and shouldEvalBoss and bossRepSlot and slotName and not useSyntheticJewel and (os.clock() - tClockStart) < (budgetSec - 0.018) then
        local bBase = eval_boss_skill(b, { repSlotName = bossRepSlot, repItem = simItem })
        local baseBossDps = bBase and bBase.dps or nil
        if baseBossDps and baseBossDps > 0.001 then
            local ranked = {}
            for _, g in ipairs(normalGroups) do
                if g._evaluated then ranked[#ranked + 1] = g end
            end
            table.sort(ranked, function(a, c) return (a.maxDeltaScore or 0) > (c.maxDeltaScore or 0) end)
            local bossLimit = (mode == "full") and 5 or 3
            for k = 1, math.min(bossLimit, #ranked) do
                if (os.clock() - tClockStart) >= budgetSec then break end
                local g = ranked[k]
                local topTier = g.tiers[#g.tiers]
                local pt = get_parsed_craft_mod(topTier.modId, topTier._modData)
                local bPct = evaluator.evalBoss(pt, bossRepSlot, baseBossDps)
                if bPct ~= nil then
                    g.maxDeltaBossDpsPct = round_n(bPct, 2)
                    topTier.deltaBossDpsPct = g.maxDeltaBossDpsPct
                end
            end
        end
    end

    -- Stage 2: Closed-form Craft Action EV (<2ms!)
    local actions = {}
    local exaltTiers = {}
    local prefixExaltTiers = {}
    local suffixExaltTiers = {}
    local homogTiers = {}
    local whittleTiers = {}
    local regalTiers = {}
    local totalNormalExaltWeight = 0
    local totalRegalWeight = 0
    local totalWhittleWeight = 0

    for _, grp in ipairs(normalGroups) do
        if grp.canExalt then
            totalNormalExaltWeight = totalNormalExaltWeight + (grp.groupWeight or 0)
        end
        if grp.canRegal then
            totalRegalWeight = totalRegalWeight + (grp.groupWeight or 0)
        end
        if grp.canWhittle then
            totalWhittleWeight = totalWhittleWeight + (grp.groupWeight or 0)
        end
        -- When budgetCapped on normalGroups, exclude unevaluated 0-delta groups from EV pools
        -- so they never artificially dilute expected value!
        if (not normalBudgetCapped) or grp._evaluated then
            for _, t in ipairs(grp.tiers) do
                if grp.canExalt then
                    exaltTiers[#exaltTiers + 1] = t
                    if grp.kind == "Prefix" then prefixExaltTiers[#prefixExaltTiers + 1] = t
                    elseif grp.kind == "Suffix" then suffixExaltTiers[#suffixExaltTiers + 1] = t end
                    if grp.homogenisingMatch then homogTiers[#homogTiers + 1] = t end
                end
                if grp.canWhittle then
                    whittleTiers[#whittleTiers + 1] = t
                end
                if grp.canRegal then
                    regalTiers[#regalTiers + 1] = t
                end
            end
        end
    end

    local function push_action(act)
        if act then actions[#actions + 1] = act end
    end

    -- Exact Whittling replacement EV averaging uniformly (1 / #tied) across every tied lowest-level candidate
    local function eval_whittling_ev(id, name, currencyItems, minLevel)
        if not whittlingTarget or not whittlingTarget.tiedCandidates or #whittlingTarget.tiedCandidates == 0 then
            return nil
        end
        local cands = whittlingTarget.tiedCandidates
        local nValid = 0
        local sumEvD, sumEvE, sumEvS = 0.0, 0.0, 0.0
        local sumHitP, sumBigP = 0.0, 0.0
        local unionTiers = {}
        local unionWeight = 0.0
        local poolMax = 0

        for _, cand in ipairs(cands) do
            local cOpenP = openPrefixes + ((cand.kind == "Prefix") and 1 or 0)
            local cOpenS = openSuffixes + ((cand.kind == "Suffix") and 1 or 0)
            local bTiers = {}
            local bTotW = 0.0
            for _, grp in ipairs(normalGroups) do
                if ((not normalBudgetCapped) or grp._evaluated) and grp.canWhittle then
                    local kindOk = (grp.kind == "Prefix" and cOpenP > 0) or (grp.kind == "Suffix" and cOpenS > 0)
                    local grpOk = (not grp.whittleOnly) or (grp.group == cand.group)
                    if kindOk and grpOk then
                        for _, t in ipairs(grp.tiers) do
                            if t.level >= minLevel and t.weight > 0 then
                                bTiers[#bTiers + 1] = t
                                bTotW = bTotW + t.weight
                            end
                        end
                    end
                end
            end
            if #bTiers > 0 and bTotW > 0 then
                local bD, bE, bS, bHitW, bBigW = 0.0, 0.0, 0.0, 0.0, 0.0
                for _, t in ipairs(bTiers) do
                    local w = t.weight
                    local d = t.deltaDpsPct + cand.remD
                    local e = t.deltaEhpPct + cand.remE
                    local s = t.deltaScore + cand.remS
                    bD = bD + w * d
                    bE = bE + w * e
                    bS = bS + w * s
                    if s >= 1.0 then bHitW = bHitW + w end
                    if s >= 3.0 then bBigW = bBigW + w end
                    -- Store scaled tier contribution for aggregate topHits
                    unionTiers[#unionTiers + 1] = {
                        group = t.group,
                        modId = t.modId,
                        kind = t.kind,
                        text = t.text,
                        level = t.level,
                        deltaDpsPct = d,
                        deltaEhpPct = e,
                        deltaScore = s,
                        weight = w / bTotW,
                    }
                end
                sumEvD = sumEvD + (bD / bTotW)
                sumEvE = sumEvE + (bE / bTotW)
                sumEvS = sumEvS + (bS / bTotW)
                sumHitP = sumHitP + (bHitW / bTotW)
                sumBigP = sumBigP + (bBigW / bTotW)
                unionWeight = unionWeight + 1.0
                if #bTiers > poolMax then poolMax = #bTiers end
                nValid = nValid + 1
            end
        end

        if nValid == 0 then return nil end
        return {
            id = id,
            name = name,
            category = "chaos",
            currencyItems = currencyItems,
            minLevel = minLevel,
            poolSize = poolMax,
            evDpsPct = round_n(sumEvD / nValid, 2),
            evEhpPct = round_n(sumEvE / nValid, 2),
            evScore = round_n(sumEvS / nValid, 2),
            hitChancePct = round_n(math.max(0.0, math.min(100.0, (sumHitP / nValid) * 100.0)), 1),
            bigHitChancePct = round_n(math.max(0.0, math.min(100.0, (sumBigP / nValid) * 100.0)), 1),
            brickWarning = whittlingTarget.brickWarning == true,
            warning = whittlingTarget.brickReason,
            topHits = build_top_hits(unionTiers, unionWeight),
        }
    end

    if rarity == "NORMAL" then
        push_action(eval_single_draw_ev("transmute", "Orb of Transmutation", "magic", { "Orb of Transmutation" }, 1, exaltTiers))
        if not isFlaskOrCharm then
            local alch2 = eval_two_draw_ev("alchemy", "Orb of Alchemy (4 mods)", "magic", { "Orb of Alchemy" }, 1, exaltTiers, openPrefixes, openSuffixes)
            if alch2 then
                -- Alchemy rolls 4 mods (~2x 2-draw without-replacement baseline)
                alch2.evDpsPct = round_n(alch2.evDpsPct * 1.85, 2)
                alch2.evEhpPct = round_n(alch2.evEhpPct * 1.85, 2)
                alch2.evScore = round_n(alch2.evScore * 1.85, 2)
                -- Exact 4-mod hit odds analytically from single-draw probabilities: 1 - (1 - p1)^4
                local hit1W, big1W, tot1W = 0.0, 0.0, 0.0
                for _, t in ipairs(exaltTiers) do
                    if t.level >= 1 and t.weight > 0 then
                        tot1W = tot1W + t.weight
                        if t.deltaScore >= 1.0 then hit1W = hit1W + t.weight end
                        if t.deltaScore >= 3.0 then big1W = big1W + t.weight end
                    end
                end
                if tot1W > 0 then
                    local pHit1 = hit1W / tot1W
                    local pBig1 = big1W / tot1W
                    local pHit4 = 1.0 - ((1.0 - pHit1) ^ 4)
                    local pBig4 = 1.0 - ((1.0 - pBig1) ^ 4)
                    alch2.hitChancePct = round_n(math.max(alch2.hitChancePct, math.min(100.0, pHit4 * 100.0)), 1)
                    alch2.bigHitChancePct = round_n(math.max(alch2.bigHitChancePct, math.min(100.0, pBig4 * 100.0)), 1)
                end
                push_action(alch2)
            end
        end
    elseif rarity == "MAGIC" then
        if (openPrefixes + openSuffixes) >= 1 then
            push_action(eval_single_draw_ev("augment", "Orb of Augmentation", "magic", { "Orb of Augmentation" }, 1, exaltTiers))
        end
        if canRegal then
            push_action(eval_single_draw_ev("regal", "Regal Orb", "magic", { "Regal Orb" }, 1, regalTiers))
            push_action(eval_single_draw_ev("greater_regal", "Greater Regal Orb (ilvl 35+)", "magic", { "Greater Regal Orb" }, 35, regalTiers))
            push_action(eval_single_draw_ev("perfect_regal", "Perfect Regal Orb (ilvl 50+)", "magic", { "Perfect Regal Orb" }, 50, regalTiers))
        end
    elseif rarity == "RARE" then
        -- 1. Exalted / Greater Exalted / Perfect Exalted
        if (openPrefixes + openSuffixes) >= 1 and not isFlaskOrCharm then
            push_action(eval_single_draw_ev("exalt", "Exalted Orb", "exalt", { "Exalted Orb" }, 1, exaltTiers))
            push_action(eval_single_draw_ev("greater_exalt", "Greater Exalted Orb (35+)", "exalt", { "Greater Exalted Orb" }, 35, exaltTiers))
            push_action(eval_single_draw_ev("perfect_exalt", "Perfect Exalted Orb (50+)", "exalt", { "Perfect Exalted Orb" }, 50, exaltTiers))

            -- 2. Omen + Exalt combos
            if openPrefixes >= 1 then
                push_action(eval_single_draw_ev("sinistral_exalt", "Sinistral Exaltation (Prefix)", "omen_exalt", { "Omen of Sinistral Exaltation", "Exalted Orb" }, 1, prefixExaltTiers))
            end
            if openSuffixes >= 1 then
                push_action(eval_single_draw_ev("dextral_exalt", "Dextral Exaltation (Suffix)", "omen_exalt", { "Omen of Dextral Exaltation", "Exalted Orb" }, 1, suffixExaltTiers))
            end
            if #homogTiers > 0 then
                push_action(eval_single_draw_ev("homogenising_exalt", "Homogenising Exaltation", "omen_exalt", { "Omen of Homogenising Exaltation", "Exalted Orb" }, 1, homogTiers))
                push_action(eval_single_draw_ev("homog_greater_exalt", "Homogenising + Greater Exalt (35+)", "omen_exalt", { "Omen of Homogenising Exaltation", "Greater Exalted Orb" }, 35, homogTiers))
            end
            if (openPrefixes + openSuffixes) >= 2 then
                push_action(eval_two_draw_ev("greater_exaltation_omen", "Omen of Greater Exaltation (2x)", "omen_exalt", { "Omen of Greater Exaltation", "Exalted Orb" }, 1, exaltTiers, openPrefixes, openSuffixes))
            end
        end

        -- 3. Omen of Whittling + Chaos / Greater Chaos / Perfect Chaos (exact tie-averaged EV!)
        if whittlingTarget and #whittleTiers > 0 then
            push_action(eval_whittling_ev("whittling_chaos", "Omen of Whittling + Chaos Orb", { "Omen of Whittling", "Chaos Orb" }, 1))
            push_action(eval_whittling_ev("whittling_greater_chaos", "Whittling + Greater Chaos (35+)", { "Omen of Whittling", "Greater Chaos Orb" }, 35))
            push_action(eval_whittling_ev("whittling_perfect_chaos", "Whittling + Perfect Chaos (50+)", { "Omen of Whittling", "Perfect Chaos Orb" }, 50))
        end

        -- 4. Abyssal Bone Desecration (Exact 1-of-3 & 1-of-6 Order-Statistic EV!)
        if canDesecrate then
            local preservedBone, ancientBone, gnawedBone = select_bone_names(item)
            local bonePool = {}
            local allowP = (hasUnrevealedDesecrated and unrevP > 0) or (not hasUnrevealedDesecrated and openPrefixes > 0)
            local allowS = (hasUnrevealedDesecrated and unrevS > 0) or (not hasUnrevealedDesecrated and openSuffixes > 0)
            for _, grp in ipairs(normalGroups) do
                if ((not normalBudgetCapped) or grp._evaluated) and not grp.whittleOnly and ((grp.kind == "Prefix" and allowP) or (grp.kind == "Suffix" and allowS)) then
                    for _, t in ipairs(grp.tiers) do bonePool[#bonePool + 1] = t end
                end
            end
            local amanamuPool, ulamanPool, kurgalPool = {}, {}, {}
            for _, grp in ipairs(desecratedGroups) do
                if grp._evaluated then
                    for _, t in ipairs(grp.tiers) do
                        bonePool[#bonePool + 1] = t
                        if grp.lordTag == "Amanamu" then amanamuPool[#amanamuPool + 1] = t
                        elseif grp.lordTag == "Ulaman" then ulamanPool[#ulamanPool + 1] = t
                        elseif grp.lordTag == "Kurgal" then kurgalPool[#kurgalPool + 1] = t end
                    end
                end
            end
            local boneLabel = (gnawedBone and itemLevel > 0 and itemLevel <= 64) and gnawedBone or preservedBone
            push_action(eval_order_stat_ev("preserved_bone", boneLabel .. " (1-of-3 Unveil)", "desecrate", { boneLabel }, 1, bonePool, 3))
            if ancientBone then
                push_action(eval_order_stat_ev("ancient_bone", ancientBone .. " (1-of-3, 40+)", "desecrate", { ancientBone }, 40, bonePool, 3))
            end
            push_action(eval_order_stat_ev("abyssal_echoes", "Abyssal Echoes + " .. boneLabel .. " (1-of-6)", "desecrate", { "Omen of Abyssal Echoes", boneLabel }, 1, bonePool, 6))
            if #amanamuPool > 0 then
                push_action(eval_order_stat_ev("omen_liege", "Omen of the Liege (Amanamu)", "desecrate", { "Omen of the Liege", boneLabel }, 1, amanamuPool, 3))
            end
            if #ulamanPool > 0 then
                push_action(eval_order_stat_ev("omen_sovereign", "Omen of the Sovereign (Ulaman)", "desecrate", { "Omen of the Sovereign", boneLabel }, 1, ulamanPool, 3))
            end
            if #kurgalPool > 0 then
                push_action(eval_order_stat_ev("omen_blackblooded", "Omen of the Blackblooded (Kurgal)", "desecrate", { "Omen of the Blackblooded", boneLabel }, 1, kurgalPool, 3))
            end
        end
    end

    -- Full mode additions: Essences, Bloodvials, Liquid Emotions, Vaal Corruption
    local essencesOut = {}
    local bloodvialsOut = {}
    local emotionsOut = {}
    local bloodmarkedGroups = {}

    if mode == "full" then
        -- Essences (dedicated slice up to 132ms so Essences are never starved by normal groups)
        local essBudget = math.max(budgetSec - 0.018, (os.clock() - tClockStart) + 0.032)
        if not isJewel and not isFlaskOrCharm then
            local essList, essActs = compute_essences_full(b, item, rarity, occupiedGroups, existingMods, evaluator, whittlingTarget, tClockStart, essBudget)
            essencesOut = essList
            for _, act in ipairs(essActs) do push_action(act) end
        end

        -- Bloodvials (ModBloodmarked.lua — only 3-9 suffixes per base, always evaluate cleanly!)
        if rarity == "RARE" and openSuffixes >= 1 and not hasBloodmarked and not isJewel and not isFlaskOrCharm and b.data.itemMods and b.data.itemMods.Bloodmarked then
            bloodmarkedGroups = collect_pool_groups(item, b.data.itemMods.Bloodmarked, "bloodmarked", effectiveTags, occupiedGroups, effectiveIlvl, nil, existingModTagsSet, nil)
            apply_pool_weights(bloodmarkedGroups, weightsOverlay)
            local bvBudget = math.max(budgetSec, (os.clock() - tClockStart) + 0.028)
            local byVial = {}
            for _, grp in ipairs(bloodmarkedGroups) do
                if (os.clock() - tClockStart) < bvBudget then
                    evaluate_group_tiers(grp, evaluator, baseM, tClockStart, bvBudget)
                    evaluatedGroupsCount = evaluatedGroupsCount + 1
                else
                    budgetCapped = true
                end
                for _, mt in ipairs(grp.modTags or {}) do
                    local vName = CRAFT_BLOODVIAL_BY_TAG[mt]
                    if vName then
                        byVial[vName] = byVial[vName] or {}
                        for _, t in ipairs(grp.tiers) do
                            byVial[vName][#byVial[vName] + 1] = t
                        end
                    end
                end
            end
            local bestVialAct = nil
            for vName, vTiers in pairs(byVial) do
                local vAct = eval_single_draw_ev(
                    "bloodvial_" .. vName:lower():gsub("[^a-z0-9]+", "_"),
                    vName,
                    "bloodvial",
                    { vName },
                    1,
                    vTiers
                )
                if vAct then
                    bloodvialsOut[#bloodvialsOut + 1] = {
                        name = vName,
                        poolSize = vAct.poolSize,
                        evDpsPct = vAct.evDpsPct,
                        evEhpPct = vAct.evEhpPct,
                        evScore = vAct.evScore,
                        hitChancePct = vAct.hitChancePct,
                        topHits = vAct.topHits,
                    }
                    if not bestVialAct or vAct.evScore > bestVialAct.evScore then
                        bestVialAct = vAct
                    end
                end
            end
            table.sort(bloodvialsOut, function(a, c)
                if a.evScore ~= c.evScore then return a.evScore > c.evScore end
                return a.name < c.name
            end)
            if bestVialAct then push_action(bestVialAct) end
        end

        -- Liquid Emotions for Jewels (dedicated slice so Jewel emotions always evaluate cleanly)
        if isJewel then
            local emoBudget = math.max(budgetSec, (os.clock() - tClockStart) + 0.035)
            local emoList, emoActs = compute_emotions_full(b, item, occupiedGroups, evaluator, tClockStart, emoBudget, openPrefixes, openSuffixes, effectiveIlvl)
            emotionsOut = emoList
            for _, act in ipairs(emoActs) do push_action(act) end
        end

        -- Vaal Corruption outcomes
        corruptedPoolOut = build_corrupted_outcomes(true)
    end

    -- Sort actions by evScore descending
    table.sort(actions, function(a, c)
        if a.evScore ~= c.evScore then return a.evScore > c.evScore end
        return a.name < c.name
    end)

    -- Serialize combined groups (normal + desecrated + bloodmarked)
    local groupsOut = {}
    local totalDesWeight = 0
    for _, g in ipairs(desecratedGroups) do totalDesWeight = totalDesWeight + (g.groupWeight or 0) end
    local totalBmWeight = 0
    for _, g in ipairs(bloodmarkedGroups) do totalBmWeight = totalBmWeight + (g.groupWeight or 0) end

    local isFullRareWhittle = (rarity == "RARE" and (openPrefixes + openSuffixes) == 0 and whittlingTarget ~= nil)
    for _, g in ipairs(normalGroups) do
        if isFullRareWhittle then
            if g.canWhittle then
                groupsOut[#groupsOut + 1] = serialize_craft_group(g, totalWhittleWeight)
            end
        elseif not g.whittleOnly then
            local denom = totalNormalExaltWeight
            if rarity == "MAGIC" then
                if (openPrefixes + openSuffixes) == 0 then
                    denom = totalRegalWeight
                elseif g.canExalt then
                    denom = totalNormalExaltWeight
                elseif g.canRegal then
                    denom = totalRegalWeight
                end
            elseif not g.canExalt then
                if g.canRegal and totalRegalWeight > 0 then
                    denom = totalRegalWeight
                elseif g.canWhittle and totalWhittleWeight > 0 then
                    denom = totalWhittleWeight
                end
            end
            groupsOut[#groupsOut + 1] = serialize_craft_group(g, denom)
        end
    end
    for _, g in ipairs(desecratedGroups) do
        groupsOut[#groupsOut + 1] = serialize_craft_group(g, totalDesWeight)
    end
    for _, g in ipairs(bloodmarkedGroups) do
        groupsOut[#groupsOut + 1] = serialize_craft_group(g, totalBmWeight)
    end
    table.sort(groupsOut, function(a, c)
        if a.maxDeltaScore ~= c.maxDeltaScore then return a.maxDeltaScore > c.maxDeltaScore end
        if a.pool ~= c.pool then return a.pool < c.pool end
        return a.group < c.group
    end)

    collectgarbage("step", 50)
    ARC_BRIDGE.state.totalCalcs = ARC_BRIDGE.state.totalCalcs + 1

    return {
        ok = true,
        mode = mode,
        craftable = true,
        lockReason = nil,
        slotName = slotName,
        baseName = baseName,
        baseType = baseType,
        subType = subType,
        rarity = rarity,
        itemLevel = itemLevel,
        corrupted = corrupted,
        doubleCorrupted = doubleCorrupted,
        sanctified = sanctified,
        mirrored = mirrored,
        desecrated = desecrated,
        hasUnrevealedDesecrated = hasUnrevealedDesecrated,
        hasFractured = hasFractured,
        hasBloodmarked = hasBloodmarked,
        inferredAffixes = inferredAffixes,
        maxPrefixes = maxPrefixes,
        maxSuffixes = maxSuffixes,
        prefixCount = prefixCount,
        suffixCount = suffixCount,
        openPrefixes = openPrefixes,
        openSuffixes = openSuffixes,
        existingModTags = existingModTagsList,
        lockoutTags = lockoutTagsList,
        existingMods = existingModsOut,
        whittlingTarget = whittlingTargetOut,
        ilvlBreakpoints = ilvlBreakpoints,
        weightMode = weightMode,
        weightSource = weightsOverlay.source,
        budgetCapped = budgetCapped,
        evaluatedGroups = evaluatedGroupsCount,
        baseDps = round_n(baseDps, 1),
        baseEhp = round_n(baseEhp, 1),
        actions = actions,
        groups = groupsOut,
        essences = essencesOut,
        bloodvials = bloodvialsOut,
        emotions = emotionsOut,
        corruptedPool = corruptedPoolOut,
        elapsedMs = safe_u32(GetTime() - t0),
        cached = false,
    }
end

-- Exact PoB2 "Preview Slam" simulator for Tab 4 Crafting Explorer
function ARC_BRIDGE.preview_craft_mod(req)
    local t0 = GetTime()
    req = type(req) == "table" and req or {}
    local rawText = opt_str(req.rawText)
    if not rawText then
        return { ok = false, error = "Empty item text" }
    end
    local modId = opt_str(req.modId) or ""
    local modText = opt_str(req.modText) or ""
    if modId == "" and modText == "" then
        return { ok = false, error = "Missing modId or modText to preview" }
    end

    local b = __mainObject__.main.modes["BUILD"]
    if not b then
        return { ok = false, error = "PoB2 build state not initialized" }
    end
    if not ARC_BRIDGE.state.calcFunc then
        refresh_warm_calculators()
    end

    local okParse, simItem = pcall(function() return new("Item"):Item(rawText) end)
    if not okParse or not simItem or not simItem.base then
        return { ok = false, error = "Unable to parse PoE 2 item text" }
    end

    local origItemState = {
        spiritValue = simItem.spiritValue,
        charmLimit = simItem.charmLimit,
        quality = simItem.quality,
        craftedQuality = simItem.craftedQuality,
    }
    local function reset_sim_scalars()
        simItem.spiritValue = origItemState.spiritValue
        simItem.charmLimit = origItemState.charmLimit
        simItem.quality = origItemState.quality
        simItem.craftedQuality = origItemState.craftedQuality
        simItem.activeBondedState = nil
    end

    local slotName, useSyntheticJewel = resolve_craft_slot(b, simItem, req.slotName)
    if not slotName and not useSyntheticJewel then
        return { ok = false, error = "No valid equipment slot found for preview" }
    end

    -- Resolve mod lines by modId across all PoB2 tables, or fallback to modText
    local modData = nil
    if modId ~= "" and b.data and b.data.itemMods then
        modData = (simItem.affixes and simItem.affixes[modId])
            or b.data.itemMods.Item[modId]
            or b.data.itemMods.Desecrated[modId]
            or b.data.itemMods.Bloodmarked[modId]
            or b.data.itemMods.Exclusive[modId]
            or b.data.itemMods.Corruption[modId]
            or b.data.itemMods.Jewel[modId]
            or b.data.itemMods.Flask[modId]
            or b.data.itemMods.Charm[modId]
    end

    local expandedCandidates = nil
    local parsedEntry = nil
    if modData then
        local expanded = expand_essence_placeholder(modId, modData, simItem)
        if expanded and #expanded == 1 then
            parsedEntry = get_parsed_craft_mod(modId .. "#" .. table.concat(expanded[1], "|"), modData, expanded[1])
        elseif expanded and #expanded > 1 then
            local mtLo = modText:lower()
            local matchedLines = nil
            for _, linesArr in ipairs(expanded) do
                local joinedLo = table.concat(linesArr, " "):lower()
                if (mtLo:find("strength", 1, true) and joinedLo:find("strength", 1, true))
                    or (mtLo:find("dexterity", 1, true) and joinedLo:find("dexterity", 1, true))
                    or (mtLo:find("intelligence", 1, true) and joinedLo:find("intelligence", 1, true)) then
                    matchedLines = linesArr
                    break
                end
            end
            if matchedLines then
                parsedEntry = get_parsed_craft_mod(modId .. "#" .. table.concat(matchedLines, "|"), modData, matchedLines)
            else
                expandedCandidates = {}
                for _, linesArr in ipairs(expanded) do
                    local pe = get_parsed_craft_mod(modId .. "#" .. table.concat(linesArr, "|"), modData, linesArr)
                    if pe and pe.parseable then
                        expandedCandidates[#expandedCandidates + 1] = pe
                    end
                end
                parsedEntry = expandedCandidates[1]
            end
        else
            parsedEntry = get_parsed_craft_mod(modId, modData)
        end
    else
        local rawLines = {}
        for line in (modText:gsub(" / ", "\n") .. "\n"):gmatch("(.-)\n") do
            local cl = craft_trim(line)
            if cl ~= "" then rawLines[#rawLines + 1] = cl end
        end
        parsedEntry = get_parsed_craft_mod(nil, nil, rawLines)
    end

    if not parsedEntry or not parsedEntry.parseable then
        return {
            ok = true,
            slotName = slotName or "Jewel",
            modId = modId,
            modText = (parsedEntry and parsedEntry.resolvedText) or modText,
            deltaDpsPct = 0,
            deltaEhpPct = 0,
            deltaBossDpsPct = nil,
            newDps = 0,
            newEhp = 0,
            newManaNet = 0,
            summary = "Modifier has no direct PoB2 stat delta (utility/conditional)",
            elapsedMs = safe_u32(GetTime() - t0),
        }
    end

    -- Baseline
    local baseOut, baseEnv
    if useSyntheticJewel then
        local node = { id = 9999999, type = "Normal", allocMode = 0, modList = simItem.modList or {} }
        baseOut, baseEnv = run_calc_with_env(b, { addNodes = { [node] = true } }, false, false)
    else
        baseOut, baseEnv = run_calc_with_env(b, { repSlotName = slotName, repItem = simItem }, false, false)
    end
    local baseM = extract_output_metrics(baseOut or {}, baseEnv)
    local baseDps = safe_num((baseOut and baseOut.CombinedDPS) or baseM.combinedDps, safe_num((baseOut and baseOut.TotalDPS) or baseM.totalDps, 0))
    if baseDps <= 0 then baseDps = safe_num((baseOut and baseOut.TotalDPS) or baseM.totalDps, 0) end
    local baseEhp = safe_max_hit((baseOut and baseOut.TotalEHP) or baseM.totalEhp)

    local bossRepSlot, shouldEvalBoss = nil, false
    if slotName then
        bossRepSlot, shouldEvalBoss = resolve_boss_rep_slot(b, slotName, ARC_BRIDGE.state.bossSkillIndex)
    end
    local baseBossDps = nil
    if ARC_BRIDGE.state.bossProfile and shouldEvalBoss and bossRepSlot and slotName and not useSyntheticJewel then
        local bBase = eval_boss_skill(b, { repSlotName = bossRepSlot, repItem = simItem })
        if bBase and bBase.dps then baseBossDps = bBase.dps end
    end

    -- For multi-variant Essence placeholders (e.g. EssenceDisplayAttributes* without explicit attribute),
    -- evaluate each variant cleanly and pick the highest-impact attribute for this character!
    local targetList = (modData and modData.type == "Corrupted") and simItem.enchantModLines or simItem.explicitModLines
    local origTargetLen = #targetList
    if expandedCandidates and #expandedCandidates > 1 then
        local bestPe = expandedCandidates[1]
        local bestScore = -1e18
        for _, candPe in ipairs(expandedCandidates) do
            for _, ml in ipairs(candPe.lines) do
                targetList[#targetList + 1] = ml
            end
            reset_sim_scalars()
            pcall(function() simItem:BuildModList() end)
            local cOut, cEnv
            if useSyntheticJewel then
                local node = { id = 9999999, type = "Normal", allocMode = 0, modList = simItem.modList or {} }
                cOut, cEnv = run_calc_with_env(b, { addNodes = { [node] = true } }, false, false)
            else
                cOut, cEnv = run_calc_with_env(b, { repSlotName = slotName, repItem = simItem }, false, false)
            end
            local cM = extract_output_metrics(cOut or {}, cEnv)
            local cDps = safe_num((cOut and cOut.CombinedDPS) or cM.combinedDps, safe_num((cOut and cOut.TotalDPS) or cM.totalDps, 0))
            if cDps <= 0 then cDps = safe_num((cOut and cOut.TotalDPS) or cM.totalDps, 0) end
            local cEhp = safe_max_hit((cOut and cOut.TotalEHP) or cM.totalEhp)
            local dD = (baseDps > 0.001) and compute_pct_delta(baseDps, cDps) or 0
            local dE = (baseEhp > 0.001) and compute_pct_delta(baseEhp, cEhp) or 0
            local sc = (baseDps > 0.001) and (dD + 0.35 * dE) or dE
            if sc > bestScore then
                bestScore = sc
                bestPe = candPe
            end
            for k = #targetList, origTargetLen + 1, -1 do
                targetList[k] = nil
            end
            reset_sim_scalars()
        end
        parsedEntry = bestPe
    end

    -- Apply slammed mod & calculate exact PoB2 post-slam metrics
    for _, ml in ipairs(parsedEntry.lines) do
        targetList[#targetList + 1] = ml
    end
    reset_sim_scalars()
    pcall(function() simItem:BuildModList() end)

    local newOut, newEnv
    if useSyntheticJewel then
        local node = { id = 9999999, type = "Normal", allocMode = 0, modList = simItem.modList or {} }
        newOut, newEnv = run_calc_with_env(b, { addNodes = { [node] = true } }, false, false)
    else
        newOut, newEnv = run_calc_with_env(b, { repSlotName = slotName, repItem = simItem }, false, false)
    end
    local newM = extract_output_metrics(newOut or {}, newEnv)
    local newDps = safe_num((newOut and newOut.CombinedDPS) or newM.combinedDps, safe_num((newOut and newOut.TotalDPS) or newM.totalDps, 0))
    if newDps <= 0 then newDps = safe_num((newOut and newOut.TotalDPS) or newM.totalDps, 0) end
    local newEhp = safe_max_hit((newOut and newOut.TotalEHP) or newM.totalEhp)
    local deltaDpsPct = (baseDps > 0.001) and compute_pct_delta(baseDps, newDps) or 0
    local deltaEhpPct = (baseEhp > 0.001) and compute_pct_delta(baseEhp, newEhp) or 0

    local deltaBossDpsPct = nil
    if baseBossDps and baseBossDps > 0.001 and not useSyntheticJewel then
        local bNew = eval_boss_skill(b, { repSlotName = bossRepSlot, repItem = simItem })
        if bNew and bNew.dps then
            deltaBossDpsPct = compute_pct_delta(baseBossDps, bNew.dps)
        end
    end

    local summary = string.format("%+.1f%% DPS · %+.1f%% eHP", deltaDpsPct, deltaEhpPct)
    if deltaBossDpsPct ~= nil then
        summary = string.format("%+.1f%% Clear · %+.1f%% Boss · %+.1f%% eHP", deltaDpsPct, deltaBossDpsPct, deltaEhpPct)
    end

    ARC_BRIDGE.state.totalCalcs = ARC_BRIDGE.state.totalCalcs + 1
    return {
        ok = true,
        slotName = slotName or "Jewel",
        modId = modId,
        modText = parsedEntry.resolvedText,
        deltaDpsPct = round_n(deltaDpsPct, 2),
        deltaEhpPct = round_n(deltaEhpPct, 2),
        deltaBossDpsPct = deltaBossDpsPct and round_n(deltaBossDpsPct, 2) or nil,
        newDps = round_n(newDps, 1),
        newEhp = round_n(newEhp, 1),
        newManaNet = safe_num(newM.manaSustainNet, 0),
        summary = summary,
        elapsedMs = safe_u32(GetTime() - t0),
    }
end

return ARC_BRIDGE
