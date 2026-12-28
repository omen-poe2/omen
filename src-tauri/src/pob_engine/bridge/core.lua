-- Omen v7.3 — Embedded Path of Building 2 Lua Bridge
-- Runs inside the dedicated warm LuaJIT worker thread after Launch.lua boot.
-- Provides deterministic, slot-validated, memory-safe, zero-ilvl-bias PoB2 calculations.

local B = ... or {}
ARC_BRIDGE = ARC_BRIDGE or {}
ARC_BRIDGE._internal = B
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

-- Omen v8.1.3: Non-invasive PoE 2 1.0 fallback shims for weapon base implicits not yet in upstream PoB2 ModParser.lua.
-- Always defers to upstream modLib.parseMod first so native PoB2 updates take precedence automatically.
if type(modLib) == "table" and type(modLib.parseMod) == "function" and type(modLib.createMod) == "function" and not ARC_BRIDGE._wrappedParseMod then
    local orig_parse_mod = modLib.parseMod
    local function parse_poe2_1_0_fallback(line)
        if type(line) ~= "string" then return nil end
        local trimmed = line:match("^%s*(.-)%s*$")
        if not trimmed or trimmed == "" then return nil end
        local lo = trimmed:lower()

        -- Esoteric / Arch Crossbow implicit: "(15-20)% chance to double Projectiles of Merging Skills"
        local mergePct = lo:match("^(%d+%.?%d*)%% chance to double projectiles of merging skills$")
        if mergePct and SkillType and SkillType.Merging then
            local n = tonumber(mergePct)
            if n and n > 0 then
                return { modLib.createMod("ProjectileCount", "MORE", n, nil, 0, 0, { type = "SkillType", skillType = SkillType.Merging }) }
            end
        end

        -- Bombard Crossbow implicit: "Rain Skills fire an additional Projectile" / "Rain Skills fire N additional Projectiles"
        if SkillType and SkillType.Rain then
            if lo == "rain skills fire an additional projectile" then
                return { modLib.createMod("ProjectileCount", "BASE", 1, nil, 0, 0, { type = "SkillType", skillType = SkillType.Rain }) }
            end
            local rainAdd = lo:match("^rain skills fire (%d+) additional projectiles?$")
            if rainAdd then
                local n = tonumber(rainAdd)
                if n and n > 0 then
                    return { modLib.createMod("ProjectileCount", "BASE", n, nil, 0, 0, { type = "SkillType", skillType = SkillType.Rain }) }
                end
            end
            -- Rain Bow implicit: "Bow Rain Skills fire 50% increased number of Projectiles"
            local bowRainPct = lo:match("^bow rain skills fire (%d+%.?%d*)%% increased number of projectiles$")
            if bowRainPct then
                local n = tonumber(bowRainPct)
                if n and n > 0 then
                    return { modLib.createMod("ProjectileCount", "MORE", n, nil, (ModFlag and ModFlag.Bow) or 0, 0, { type = "SkillType", skillType = SkillType.Rain }) }
                end
            end
        end

        -- Twin Bow implicit: "Bow Attacks have +50% Surpassing chance to fire an additional Projectile"
        local surpPct = lo:match("^bow attacks have %+?(%d+%.?%d*)%% surpassing chance to fire an additional projectile$")
        if surpPct then
            local n = tonumber(surpPct)
            if n and n > 0 then
                local bowAtkFlag = (ModFlag and ModFlag.Attack and ModFlag.Bow)
                    and bit.bor(ModFlag.Attack, ModFlag.Bow)
                    or ((ModFlag and ModFlag.Bow) or 0)
                return { modLib.createMod("SurpassingProjectileChance", "BASE", n, nil, bowAtkFlag, 0) }
            end
        end

        -- Active 1.0 explicit: "(7-9)% increased Mana Cost Efficiency of Spells"
        local spellEff = lo:match("^(%d+%.?%d*)%% increased mana cost efficiency of spells$")
        if spellEff and SkillType and SkillType.Spell then
            local n = tonumber(spellEff)
            if n and n > 0 then
                return { modLib.createMod("ManaCostEfficiency", "INC", n, nil, 0, 0, { type = "SkillType", skillType = SkillType.Spell }) }
            end
        end

        -- Active 1.0 explicit & Quiver implicit: "+(12-100)% Surpassing chance to Pierce a target"
        local surpPierce = lo:match("^%+?(%d+%.?%d*)%% surpassing chance to pierce a target$")
        if surpPierce then
            local n = tonumber(surpPierce)
            if n and n > 0 then
                return { modLib.createMod("PierceChance", "BASE", n) }
            end
        end

        -- Crossbow implicit: "Bolts Pierce 1 additional target" / "Bolts Pierce an additional target"
        if lo == "bolts pierce an additional target" then
            return { modLib.createMod("PierceCount", "BASE", 1, nil, (ModFlag and ModFlag.Crossbow) or 0, 0) }
        end
        local boltPierce = lo:match("^bolts pierce (%d+) additional targets?$")
        if boltPierce then
            local n = tonumber(boltPierce)
            if n and n > 0 then
                return { modLib.createMod("PierceCount", "BASE", n, nil, (ModFlag and ModFlag.Crossbow) or 0, 0) }
            end
        end

        -- Dagger / Bow implicits: "Projectile Attacks Chain an additional time" / "(25-35)% chance to Chain"
        local atkProjFlag = (ModFlag and ModFlag.Attack and ModFlag.Projectile) and bit.bor(ModFlag.Attack, ModFlag.Projectile) or 0
        if lo == "projectile attacks chain an additional time" then
            return { modLib.createMod("ChainCountMax", "BASE", 1, nil, atkProjFlag, 0) }
        end
        local projChainAdd = lo:match("^projectile attacks chain (%d+) additional times?$")
        if projChainAdd then
            local n = tonumber(projChainAdd)
            if n and n > 0 then
                return { modLib.createMod("ChainCountMax", "BASE", n, nil, atkProjFlag, 0) }
            end
        end
        local projChainChance = lo:match("^projectile attacks have (%d+%.?%d*)%% chance to chain$")
        if projChainChance then
            local n = tonumber(projChainChance)
            if n and n > 0 then
                return { modLib.createMod("ChainChance", "BASE", n, nil, atkProjFlag, 0) }
            end
        end

        -- Bow implicit: "Mark Skills have +1 to Limit"
        local markLim = lo:match("^mark skills have %+(%d+) to limit$")
        if markLim then
            local n = tonumber(markLim)
            if n and n > 0 then
                return { modLib.createMod("EnemyMarkLimit", "BASE", n) }
            end
        end

        -- Trap Tool implicit: "Skills which Throw Traps have +1 Cooldown Use"
        local trapCd = lo:match("^skills which throw traps have %+(%d+) cooldown uses?$")
        if trapCd and SkillType and SkillType.Trap then
            local n = tonumber(trapCd)
            if n and n > 0 then
                return { modLib.createMod("AdditionalCooldownUses", "BASE", n, nil, 0, 0, { type = "SkillType", skillType = SkillType.Trap }) }
            end
        end

        -- Sword implicit: "Gains 1 to 2 Added Chaos damage per Rage"
        local rMin, rMax = lo:match("^gains (%d+) to (%d+) added chaos damage per rage$")
        if rMin and rMax then
            local a, b = tonumber(rMin), tonumber(rMax)
            if a and b then
                local rageTag = { type = "Multiplier", var = "Rage" }
                return {
                    modLib.createMod("ChaosMin", "BASE", a, nil, (ModFlag and ModFlag.Attack) or 0, 0, rageTag),
                    modLib.createMod("ChaosMax", "BASE", b, nil, (ModFlag and ModFlag.Attack) or 0, 0, rageTag),
                }
            end
        end

        -- Sword implicit: "Culling Strike against Unique Enemies"
        if lo == "culling strike against unique enemies" then
            return { modLib.createMod("CanCull", "FLAG", true, nil, 0, 0, { type = "ActorCondition", actor = "enemy", var = "Unique" }) }
        end

        return nil
    end

    modLib.parseMod = function(line, isComb)
        local modList, extra = orig_parse_mod(line, isComb)
        if (not modList or #modList == 0 or extra) and not isComb then
            local fallback = parse_poe2_1_0_fallback(line)
            if fallback and #fallback > 0 then
                return fallback, nil
            end
        end
        return modList, extra
    end
    ARC_BRIDGE._wrappedParseMod = true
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
        ["quarterstaff"] = "Weapon 1",
        ["weapon2"] = "Weapon 2",
        ["weapon 2"] = "Weapon 2",
        ["offhand"] = "Weapon 2",
        ["shield"] = "Weapon 2",
        ["tower shield"] = "Weapon 2",
        ["towershield"] = "Weapon 2",
        ["crest shield"] = "Weapon 2",
        ["crestshield"] = "Weapon 2",
        ["targe"] = "Weapon 2",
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
    local spellCostES = false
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
        spellCostES = (SkillType and skillTypes[SkillType.Spell] == true)
            and skillModList and skillCfg
            and (skillModList:Flag(skillCfg, "SpellCostESInsteadOfMana") == true)
            or false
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
            if not ebProtectsMana and not spellCostES then
                manaCostPerSec = manaCost * speed
            end
        elseif (isCrossbowShot or isNamedPerShotXbow) and manaCost > 0 then
            if not ebProtectsMana and not spellCostES then
                manaCostPerSec = manaCost * speed
            end
        end
    end

    if manaCostPerSec <= 0 and manaCost > 0 and speed > 0 and not ebProtectsMana and not spellCostES and esCostPerSec <= 0 then
        manaCostPerSec = manaCost * speed
    end

    local manaRegen = (output.NetManaRegen ~= nil)
        and safe_num(output.NetManaRegen, 0)
        or safe_num(output.ManaRegenRecovery or output.ManaRegen, 0)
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
            if more > 0 and inc > -100 and efficiency > -100 and efficiencyMore > 0 then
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
    local ms = nil
    if env then
        if o and statSrc == o.Minion and env.minion and env.minion.mainSkill then
            ms = env.minion.mainSkill
        elseif env.player and env.player.mainSkill then
            ms = env.player.mainSkill
        end
    end
    if ms then
        if (ms.skillData and ms.skillData.showAverage) or (ms.skillFlags and ms.skillFlags.showAverage) then
            isShowAvg = true
        end
    elseif totalDotDpsVal > 0 and combinedDps > 0 and avgHitVal > 0 then
        local impaleVal = safe_num(statSrc.ImpaleDPS, 0)
        local combNoImpale = combinedDps - (impaleVal * cullM * resM)
        local avgScaled = avgHitVal * cullM * resM
        local withDotScaled = (totalDps + totalDotDpsVal) * cullM * resM
        if math.abs(combNoImpale - avgScaled) < math.max(1.0, avgScaled * 0.01)
            and (math.abs(combNoImpale - withDotScaled) > math.max(1.0, withDotScaled * 0.01)
                or safe_num(statSrc.CombinedAvg, 0) > (avgHitVal + impaleVal + 1.0))
        then
            isShowAvg = true
        end
    end

    if isShowAvg and totalDotDpsVal > 0 then
        local combinedAvgVal = safe_num(statSrc.CombinedAvg, 0)
        if combinedAvgVal > 0 then
            local nonAilmentDot = math.max(0, safe_num(statSrc.TotalDot, 0))
                + math.max(0, safe_num(statSrc.BurningGroundDPS, 0))
                + math.max(0, safe_num(statSrc.CausticGroundDPS, 0))
                + math.max(0, safe_num(statSrc.DecayDPS, 0))
            combinedDps = (combinedAvgVal + nonAilmentDot) * cullM * resM
        else
            local avgHitWithCull = (combinedDps > 0) and combinedDps or (avgHitVal * cullM * resM)
            local totalDotWithCull = totalDotDpsVal * cullM * resM
            combinedDps = avgHitWithCull + totalDotWithCull
        end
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
    local fullDps = safe_num(o.FullDPS, 0)
    local isMinionDps = false
    -- PoB2 writes Minion DPS under o.Minion (CalcPerform.lua:1441).
    if type(o.Minion) == "table" then
        local mTotal = safe_num(o.Minion.TotalDPS, 0)
        local mComb = safe_num(o.Minion.CombinedDPS, mTotal)
        if mComb <= 0 and mTotal > 0 then mComb = mTotal end
        local mDot = safe_num(o.Minion.TotalDotDPS, 0)
        local mFull = safe_num(o.Minion.FullDPS, 0)
        if mComb > 0 or mDot > 0 then
            local hasEnvMainSkill = (effectiveEnv ~= nil and effectiveEnv.player ~= nil and effectiveEnv.player.mainSkill ~= nil)
            local mainSkillIsMinion = hasEnvMainSkill and (effectiveEnv.player.mainSkill.minion ~= nil)
            local mEff = (mComb > 0) and mComb or mDot
            local playerHasDps = (combinedDps > 0) or (safe_num(o.TotalDotDPS, 0) > 0)
            if mainSkillIsMinion or ((not hasEnvMainSkill) and ((not playerHasDps) or (env == false and mEff > combinedDps))) then
                totalDps = (mTotal > 0) and mTotal or mComb
                combinedDps = mComb
                if mFull > fullDps then fullDps = mFull end
                isMinionDps = true
            end
        end
    end
    if combinedDps <= 0 and totalDps > 0 then combinedDps = totalDps end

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
    local modDB = effectiveEnv and effectiveEnv.player and effectiveEnv.player.modDB
    local hasModFlag = (modDB ~= nil and type(modDB.Flag) == "function")
    local hasMoM = (safe_num(o.sharedMindOverMatter, 0) > 0)
        or (o.OnlySharedMindOverMatter == true)
        or (modDB and safe_num(modDB:Sum("BASE", nil, "DamageTakenFromManaBeforeLife"), 0) > 0)
        or false
    local rawItemAttrMult = (o.GlobalItemAttributeRequirements ~= nil)
        and math.max(0.0, safe_num(o.GlobalItemAttributeRequirements, 1.0))
        or 1.0
    local rawWeaponAttrMult = (o.GlobalWeaponAttributeRequirements ~= nil)
        and math.max(0.0, safe_num(o.GlobalWeaponAttributeRequirements, 1.0))
        or 1.0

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
        fireResMax = (type(o.FireResistMax) == "number" and o.FireResistMax == o.FireResistMax)
            and math.floor(o.FireResistMax + 0.5)
            or ((type(o.FireResist) == "number" and type(o.MissingFireResist) == "number")
                and math.floor(o.FireResist + o.MissingFireResist + 0.5)
                or 75),
        coldRes = math.floor(safe_num(o.ColdResist, 0) + 0.5),
        coldResOverCap = math.floor(safe_num(o.ColdResistOverCap, 0) + 0.5),
        coldResMax = (type(o.ColdResistMax) == "number" and o.ColdResistMax == o.ColdResistMax)
            and math.floor(o.ColdResistMax + 0.5)
            or ((type(o.ColdResist) == "number" and type(o.MissingColdResist) == "number")
                and math.floor(o.ColdResist + o.MissingColdResist + 0.5)
                or 75),
        lightRes = math.floor(safe_num(o.LightningResist, 0) + 0.5),
        lightResOverCap = math.floor(safe_num(o.LightningResistOverCap, 0) + 0.5),
        lightResMax = (type(o.LightningResistMax) == "number" and o.LightningResistMax == o.LightningResistMax)
            and math.floor(o.LightningResistMax + 0.5)
            or ((type(o.LightningResist) == "number" and type(o.MissingLightningResist) == "number")
                and math.floor(o.LightningResist + o.MissingLightningResist + 0.5)
                or 75),
        chaosRes = math.floor(safe_num(o.ChaosResist, 0) + 0.5),
        chaosResOverCap = math.floor(safe_num(o.ChaosResistOverCap, 0) + 0.5),
        chaosResMax = (type(o.ChaosResistMax) == "number" and o.ChaosResistMax == o.ChaosResistMax)
            and math.floor(o.ChaosResistMax + 0.5)
            or ((type(o.ChaosResist) == "number" and type(o.MissingChaosResist) == "number")
                and math.floor(o.ChaosResist + o.MissingChaosResist + 0.5)
                or 75),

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

        lifeRegenNet = round_n(o.NetLifeRegen ~= nil and o.NetLifeRegen or o.LifeRegenRecovery, 1),
        lifeDegen = round_n(o.TotalBuildDegen or 0, 1),
        esRegenNet = round_n(o.NetEnergyShieldRegen ~= nil and o.NetEnergyShieldRegen or o.EnergyShieldRegenRecovery, 1),
        ignoreAttrReq = (hasModFlag and modDB:Flag(nil, "IgnoreAttributeRequirements")) and true or false,
        strSatisfiesMelee = (hasModFlag and modDB:Flag(nil, "StrengthSatisfiesMeleeWeaponsAndSkills")) and true or false,
        gemHighestAttr = (hasModFlag and modDB:Flag(nil, "GemAttributeRequirementsSatisfiedByHighestAttribute")) and true or false,
        itemAttrReqMult = round_n(rawItemAttrMult, 3),
        weaponAttrReqMult = round_n(rawWeaponAttrMult, 3),
        isChaosInoculation = ((hasModFlag and modDB:Flag(nil, "ChaosInoculation")) or o.ChaosInoculation == true or safe_num(o.ChaosResist, 0) >= 100) and true or false,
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

local function auto_detect_boss_skill_index(b, clearIdx)
    if not b or not b.skillsTab or not b.skillsTab.socketGroupList then
        return nil
    end
    local skillsTbl = (b.data and b.data.skills) or {}
    local DEFAULT_ATTACKS = {
        ["crossbow shot"] = true, ["default attack"] = true, ["bow shot"] = true,
        ["staff strike"] = true, ["mace strike"] = true, ["quarterstaff strike"] = true,
        ["spear stab"] = true, ["spear throw"] = true, ["sword slash"] = true,
        ["dagger stab"] = true, ["grenade"] = true, ["unarmed strike"] = true,
    }
    local DEDICATED_BOSS_SKILLS = {
        ["shockburst shards"] = true,
        ["plasma blast"] = true,
        ["hammer of the gods"] = true,
        ["snipe"] = true,
        ["comet"] = true,
        ["flameblast"] = true,
        ["supercharged slam"] = true,
        ["perfect strike"] = true,
        ["high velocity rounds"] = true,
        ["siege cascade"] = true,
        ["artillery ballista"] = true,
        ["stormcaller arrow"] = true,
        ["falling thunder"] = true,
        ["tempest bell"] = true,
    }
    local ST_SUPPORTS = {
        "close combat", "concentrated effect", "concentrated area", "heavy swing", "brutality",
        "elemental focus", "double barrel", "execute", "hourglass",
        "elemental confluence", "heft", "elemental armament", "considered casting",
    }
    local CLEAR_SUPPORTS = {
        "fork", "chain", "ricochet", "pierce", "wildshards", "scattershot",
        "proliferation", "multishot", "split",
    }

    local bestIdx = nil
    local bestScore = 0
    for idx, sg in ipairs(b.skillsTab.socketGroupList) do
        if idx ~= clearIdx and sg and sg.enabled ~= false
            and not sg.source and not sg.sourceItem and not sg.sourceNode
            and type(sg.gemList) == "table" and #sg.gemList > 0
        then
            local actGem, ge = nil, nil
            local enabledGems = 0
            local supportNames = {}
            for _, g in ipairs(sg.gemList) do
                if g and g.enabled ~= false then
                    enabledGems = enabledGems + 1
                    local gge = (g.gemData and g.gemData.grantedEffect)
                        or (g.skillId and skillsTbl[g.skillId])
                        or nil
                    if gge and not gge.support and not actGem then
                        actGem = g
                        ge = gge
                    elseif gge and gge.support then
                        supportNames[#supportNames + 1] = (g.nameSpec or gge.name or ""):lower()
                    end
                end
            end
            if actGem and ge then
                local actNm = (actGem.nameSpec or ge.name or ""):lower()
                local isDedicated = (DEDICATED_BOSS_SKILLS[actNm] == true)
                    or (actGem.skillId == "ShockburstShardsPlayer")
                local isDefault = (DEFAULT_ATTACKS[actNm] == true)
                local st = ge.skillTypes or {}
                local isNonBossUtility = SkillType and (
                    st[SkillType.AppliesCurse] == true
                    or st[SkillType.Hex] == true
                    or st[SkillType.Mark] == true
                    or st[SkillType.Warcry] == true
                    or st[SkillType.Guard] == true
                    or st[SkillType.Aura] == true
                    or st[SkillType.Banner] == true
                    or st[SkillType.Herald] == true
                    or st[SkillType.Blink] == true
                    or st[SkillType.HasReservation] == true
                    or st[SkillType.Persistent] == true
                    or st[SkillType.EmpowersOtherSkill] == true
                )
                local isDamaging = (not SkillType) or (
                    st[SkillType.Hit] == true
                    or st[SkillType.Damage] == true
                    or st[SkillType.DamageOverTime] == true
                    or st[SkillType.Minion] == true
                    or st[SkillType.CreatesMinion] == true
                    or st[SkillType.SummonsTotem] == true
                )
                local isPureBuff = SkillType and st[SkillType.Buff] == true
                    and not (st[SkillType.Minion] == true or st[SkillType.CreatesMinion] == true or st[SkillType.SummonsTotem] == true)
                    and not isDedicated

                if not isDefault and not isNonBossUtility and not isPureBuff and isDamaging then
                    -- Require either a dedicated PoE 2 boss nuke OR a real 3+ link active skill
                    if isDedicated or enabledGems >= 3 then
                        local score = (isDedicated and 100 or 10) + (enabledGems * 4)
                        for _, sn in ipairs(supportNames) do
                            for _, k in ipairs(ST_SUPPORTS) do
                                if sn:find(k, 1, true) then score = score + 12; break end
                            end
                            for _, k in ipairs(CLEAR_SUPPORTS) do
                                if sn:find(k, 1, true) then score = score - 10; break end
                            end
                        end
                        if score > bestScore then
                            bestScore = score
                            bestIdx = idx
                        end
                    end
                end
            end
        end
    end
    return bestIdx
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
                local expectedProj = (rawProj and rawProj > 1)
                    and rawProj
                    or (8 + qualBonus)
                expectedProj = math.max(1, expectedProj)
                local projCount = math.max(1, math.floor(expectedProj + 0.5))

                local mergedDps = (expectedProj * fragDps) + pulseDps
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
        if bossEval and safe_num(bossEval.dps, 0) > 0.1 then
            ARC_BRIDGE.state.bossBaseEval = bossEval
            ARC_BRIDGE.state.bossCalcBase = bossEval.out or nil
        else
            ARC_BRIDGE.state.bossBaseEval = nil
            ARC_BRIDGE.state.bossCalcBase = nil
        end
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
    -- PoB2 CalcSetup.lua:1005 defaults nil resistancePenalty to -60 (Endgame).
    -- Always export effective resistancePenalty so Endgame XMLs omitting default -60 never degrade to 0%.
    if out["resistancePenalty"] == nil then
        local effRp = sanitize_config_scalar(inp["resistancePenalty"])
        if type(effRp) == "number" then
            out["resistancePenalty"] = effRp
        else
            out["resistancePenalty"] = -60
        end
    end
    return out
end

local function serialize_gem_obj(g)
    local cnt = opt_num(g.count)
    local lvl = safe_u32(opt_num(g.level) or 1)
    local entry = {
        name = g.nameSpec or "",
        level = lvl,
        quality = safe_u32(opt_num(g.quality) or 0),
        enabled = g.enabled ~= false,
        count = (cnt and cnt >= 1) and safe_u32(cnt) or 1,
    }
    local ge = g.grantedEffect or (g.gemData and g.gemData.grantedEffect)
    if type(ge) == "table" then
        local c = ge.color
        if c == 1 then
            entry.color = "R"
        elseif c == 2 then
            entry.color = "G"
        elseif c == 3 then
            entry.color = "B"
        else
            entry.color = "W"
        end
        entry.isSupport = (ge.support == true)
        local lvlRow = (type(ge.levels) == "table") and (ge.levels[lvl] or ge.levels[1]) or nil
        if type(lvlRow) == "table" then
            local spFlat = opt_num(lvlRow.spiritReservationFlat)
            if spFlat and spFlat > 0 then
                entry.spiritCost = safe_i64(spFlat)
            end
        end
    end
    local rStr = opt_num(g.reqStr)
    local rDex = opt_num(g.reqDex)
    local rInt = opt_num(g.reqInt)
    if rStr and rStr > 0 then entry.reqStr = safe_u32(rStr) end
    if rDex and rDex > 0 then entry.reqDex = safe_u32(rDex) end
    if rInt and rInt > 0 then entry.reqInt = safe_u32(rInt) end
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
        if mergedCustomText ~= "" then
            activeCfgSet.customModsList = {
                {
                    title = "Omen Quests & Custom",
                    enabled = true,
                    text = mergedCustomText,
                }
            }
        else
            activeCfgSet.customModsList = {}
        end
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

-- Export shared internal helpers for downstream bridge modules
B.opt_str = opt_str
B.opt_num = opt_num
B.safe_num = safe_num
B.safe_u32 = safe_u32
B.safe_i64 = safe_i64
B.safe_max_hit = safe_max_hit
B.round_n = round_n
B.get_trade_helpers = get_trade_helpers
B.load_query_mods = load_query_mods
B.normalize_slot_name = normalize_slot_name
B.normalize_attr_name = normalize_attr_name
B.resolve_class_ids = resolve_class_ids
B.extract_output_metrics = extract_output_metrics
B.effective_primary_dps = effective_primary_dps
B.has_multi_full_dps = has_multi_full_dps
B.eval_boss_skill = eval_boss_skill
B.auto_detect_boss_skill_index = auto_detect_boss_skill_index
B.refresh_warm_calculators = refresh_warm_calculators
B.get_active_skill_name = get_active_skill_name
B.truncate_utf8_bytes = truncate_utf8_bytes
B.extract_xml_config_keys = extract_xml_config_keys
B.extract_imported_config_inputs = extract_imported_config_inputs
B.serialize_gem_obj = serialize_gem_obj
B.apply_combat_config = apply_combat_config
B.extract_custom_mods = extract_custom_mods
