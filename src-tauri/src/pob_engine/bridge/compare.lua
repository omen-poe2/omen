-- Omen v7.3 - Embedded PoB2 Lua Bridge: Item Parsing & Upgrade Comparison
local B = ... or (ARC_BRIDGE and ARC_BRIDGE._internal) or {}

local opt_str = B.opt_str
local opt_num = B.opt_num
local safe_num = B.safe_num
local safe_u32 = B.safe_u32
local safe_i64 = B.safe_i64
local round_n = B.round_n
local normalize_slot_name = B.normalize_slot_name
local extract_output_metrics = B.extract_output_metrics
local effective_primary_dps = B.effective_primary_dps
local has_multi_full_dps = B.has_multi_full_dps
local eval_boss_skill = B.eval_boss_skill
local refresh_warm_calculators = B.refresh_warm_calculators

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
    -- Omen v8.1.4: Non-combat / already-baked PoE 2 1.0 item structure, Charm/Flask auto-triggers & Fishing lines
    if s:match("^Used when you ") then return true end
    if s:match("^[%+%-]%d+ Prefix Modifier") or s:match("^[%+%-]%d+ Suffix Modifier") then return true end
    if s:match("^This item gains bonuses from Socketed Items as though it was ")
        or s:match("^This item gains bonuses from Socketed Soul Cores as though it was ") then
        return true
    end
    if s == "Can roll Ring Modifiers" or s == "Catalysts can be applied to this item" or s == "Bejewelled"
        or s == "Implicit Modifiers Cannot Be Changed" or s == "Historic"
        or s == "Desecration makes this item unstable"
        or s == "Can have an additional Instilled Modifier" then
        return true
    end
    if s:match("^%+%d+%% to Maximum Quality$") or s:match("^%+%d+ to maximum Sockets$") then return true end
    if s:match("%% increased Explicit .*Modifier magnitudes$")
        or s:match("%% reduced Explicit .*Modifier magnitudes$")
        or s:match("%% increased Implicit .*Modifier magnitudes$")
        or s:match("%% reduced Implicit .*Modifier magnitudes$")
        or s:match("%% increased Effect of Prefixes$")
        or s:match("%% reduced Effect of Prefixes$")
        or s:match("%% increased Effect of Suffixes$")
        or s:match("%% reduced Effect of Suffixes$")
        or s:match("Modifier magnitudes are doubled$")
        or s:match("^Can have %d+ additional Instilled Modifiers?$") then
        return true
    end
    if s:match("Fish Caught$") or s:match("Fishing Pool Consumption$") or s:match("Fishing Line Strength$") or s:match("Fishing Range$")
        or s == "Karui Stone Hook" or s == "Rhoa Feather Lure" then
        return true
    end
    return false
end

local function extract_parsed_item_info(item)
    local modLines = {}
    local unparsedCnt = 0
    local function addLines(list, category)
        if type(list) ~= "table" then return end
        for _, m in ipairs(list) do
            if type(m) == "table" and m.line and m.line ~= ""
                and (not item.CheckModLineVariant or item:CheckModLineVariant(m))
            then
                -- CRITICAL-2 fix: resolve Ctrl+Alt+C unrolled range lines via PoB2's itemLib.applyRange
                -- (matching Item.lua:2970-2973 so implicits, unique mods, and hybrid 2nd lines keep exact rolls!)
                local resolvedLine = m.line
                if m.range and itemLib and itemLib.applyRange and resolvedLine:find("%((%-?%d+%.?%d*)%-(%-?%d+%.?%d*)%)") then
                    resolvedLine = itemLib.applyRange(resolvedLine:gsub("\n", " "), m.range, m.valueScalar, m.corruptedRange)
                end
                local strictParsed = (m.extra == nil) and (
                    (m.modList ~= nil and #m.modList > 0)
                    or (m.bonded == true and m.bondedModList ~= nil and #m.bondedModList > 0)
                )
                local isMeta = is_non_sim_meta_line(resolvedLine)
                if not strictParsed and not isMeta and m.disabled ~= true and m.bonded ~= true then
                    unparsedCnt = unparsedCnt + 1
                end
                local displayParsed = strictParsed or isMeta or (m.bonded == true) or (resolvedLine:match("^%s*Grants Skill:") ~= nil)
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
        verdict = (composite >= -3.0) and "DPS_UPGRADE" or ((composite <= -4.0) and "DOWNGRADE" or "SIDEGRADE")
        tradeoffWarning = string.format("Severe survival trade-off (%.1f%% EHP for %+.1f%% DPS)", effEhp, effDps)
    elseif (effEhp >= 4.0 or worstMaxPct >= 6.0) and effDps <= -15.0 then
        -- Severe DPS trade-off: NEVER fall through to UPGRADE!
        verdict = (composite >= -3.0) and "SURVIVAL_UPGRADE" or ((composite <= -4.0) and "DOWNGRADE" or "SIDEGRADE")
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
    -- Skip weapon/item/node-granted implicit skills (e.g. mirrored Weapon 1 Swap's Crossbow Shot!)
    -- so a single-weapon build NEVER mistakes an auto-granted Swap weapon skill for an active Set II!
    for idx, sg in ipairs((b and b.skillsTab and b.skillsTab.socketGroupList) or {}) do
        if sg and sg.enabled ~= false and not sg.source and not sg.sourceItem and not sg.sourceNode then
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
    if ws == 2 then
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
        if bWs == ws and not bInAll then
            return bossIdx
        end
    end
    local skillsTbl = (b.data and b.data.skills) or {}
    local DEFAULT_ATTACKS = {
        ["crossbow shot"] = true, ["default attack"] = true, ["bow shot"] = true,
        ["staff strike"] = true, ["mace strike"] = true, ["quarterstaff strike"] = true,
        ["spear stab"] = true, ["spear throw"] = true, ["sword slash"] = true,
        ["dagger stab"] = true, ["grenade"] = true, ["unarmed strike"] = true,
    }
    for idx, sg in ipairs(b.skillsTab.socketGroupList) do
        if sg and sg.enabled ~= false and not sg.source and not sg.sourceItem and not sg.sourceNode
            and type(sg.gemList) == "table" and #sg.gemList > 0
        then
            local sgWs, inAll = get_skill_group_weapon_set(b, idx)
            if sgWs == ws and not inAll then
                local actGem, ge = nil, nil
                for _, g in ipairs(sg.gemList) do
                    if g and g.enabled ~= false then
                        local gge = (g.gemData and g.gemData.grantedEffect)
                            or (g.skillId and skillsTbl[g.skillId])
                            or nil
                        if gge and not gge.support then
                            actGem = g
                            ge = gge
                            break
                        end
                    end
                end
                if actGem and ge then
                    local actNm = (actGem.nameSpec or ge.name or ""):lower()
                    local isDefault = (DEFAULT_ATTACKS[actNm] == true)
                    local st = ge.skillTypes or {}
                    local isUtility = SkillType and (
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
                    if not isDefault and not isUtility and not isPureBuff and isDamaging then
                        return idx
                    end
                end
            end
        end
    end
    return nil
end

local function is_shield_type(t, base)
    if t == "Shield" or t == "Buckler" or t == "Tower Shield" or t == "Crest Shield" or t == "Targe" then
        return true
    end
    if type(base) == "table" and type(base.tags) == "table" and base.tags.shield == true then
        return true
    end
    return false
end

local function is_shield_item(it)
    if type(it) ~= "table" then return false end
    local t = it.type or (it.base and it.base.type)
    return is_shield_type(t, it.base)
end

local function get_valid_candidate_slots(b, item, explicitSlot)
    local clearWs = get_skill_group_weapon_set(b, ARC_BRIDGE.state.clearSkillIndex or b.mainSocketGroup or 1)
    local bossIdx = ARC_BRIDGE.state.bossSkillIndex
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
        -- PoE 2 1.0 canonical Warstaff + Focus block
        if slotName:match("^Weapon 2") and (item.type == "Focus" or (item.base and item.base.type == "Focus")) then
            local w1Name = slotName:gsub("^Weapon 2", "Weapon 1")
            local w1Slot = b.itemsTab.slots[w1Name]
            local w1Item = w1Slot and w1Slot.selItemId and b.itemsTab.items[w1Slot.selItemId]
            if w1Item and w1Item.base and (w1Item.base.type == "Quarterstaff" or (w1Item.base.type == "Staff" and w1Item.base.subType == "Warstaff")) then
                return false
            end
        end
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
        -- Generic "Jewel" / "Jewel 1" alias: fall through to probe all active "Jewel <nodeId>" sockets
        if not (explicitSlot:find("^Jewel") and item.type == "Jewel") then
            return {}
        end
    end

    local probeOrder = {}
    local subType = item.base and item.base.subType or ""
    if item.type == "Ring" then
        probeOrder = { "Ring 1", "Ring 2", "Ring 3" }
    elseif item.type == "Flask" then
        probeOrder = { "Flask 1", "Flask 2" }
    elseif item.type == "Charm" then
        local mainEnv = ARC_BRIDGE.state.mainEnv or (b.calcsTab and b.calcsTab.mainEnv)
        local modDB = mainEnv and mainEnv.player and mainEnv.player.modDB
        if modDB and modDB:Flag(nil, "CannotUseCharms") then
            return {}
        end
        local rawCharmLimit = ARC_BRIDGE.state.calcBase and ARC_BRIDGE.state.calcBase.CharmLimit
        local charmLimit = safe_u32(rawCharmLimit or 0)
        if charmLimit < 1 then charmLimit = 1 end
        if charmLimit > 6 then charmLimit = 6 end
        for ci = 1, charmLimit do
            probeOrder[#probeOrder + 1] = "Charm " .. tostring(ci)
        end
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
    elseif is_shield_item(item) or item.type == "Focus" or item.type == "Quiver" then
        probeOrder = { weapon_slot_for_set("Weapon 2", clearWs) }
        for ws = 1, wepSetCount do
            if ws ~= clearWs and has_active_weapon_set(b, ws) and find_skill_for_weapon_set(b, ws, bossIdx) ~= nil then
                probeOrder[#probeOrder + 1] = weapon_slot_for_set("Weapon 2", ws)
            end
        end
    elseif item.base and (item.base.weapon or item.type == "Wand" or item.type == "Sceptre" or item.type == "Staff" or item.type == "Quarterstaff" or item.type == "Talisman" or item.type == "Trap") then
        probeOrder = { weapon_slot_for_set("Weapon 1", clearWs), weapon_slot_for_set("Weapon 2", clearWs) }
        for ws = 1, wepSetCount do
            if ws ~= clearWs and has_active_weapon_set(b, ws) and find_skill_for_weapon_set(b, ws, bossIdx) ~= nil then
                probeOrder[#probeOrder + 1] = weapon_slot_for_set("Weapon 1", ws)
                probeOrder[#probeOrder + 1] = weapon_slot_for_set("Weapon 2", ws)
            end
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
    elseif m == "max_ehp" then
        return 0.15, 1.8, 1.5
    elseif m == "cap_resists" then
        return 0.35, 0.85, 0.85
    elseif m == "fix_spirit" then
        return 0.50, 0.45, 0.30
    elseif m == "fix_sustain" then
        return 0.45, 0.65, 0.40
    elseif m == "auto_fix" then
        return 1.0, 0.70, 0.55
    end
    return 1.0, 0.65, 0.50
end

local function clamp_num(v, lo, hi)
    if v < lo then return lo end
    if v > hi then return hi end
    return v
end

-- Shared goal-aware bonus for compute_slot_weights (isBlankDelta=true),
-- compare_items_batch, and simulate_uniques (isBlankDelta=false).
local function compute_goal_mode_bonus(mode, refM, baseM, afterM, slotName, isBlankDelta)
    local m = (opt_str(mode) or "balanced"):lower()
    if not refM or not baseM or not afterM then return 0.0 end
    if m ~= "cap_resists" and m ~= "fix_spirit" and m ~= "max_ehp" and m ~= "fix_sustain" and m ~= "auto_fix" then
        return 0.0
    end

    local isCI = (refM.isChaosInoculation == true) or ((refM.chaosRes or 0) >= 100)
    local bonus = 0.0

    -- 1. Resistance deficit closure (cap_resists / auto_fix)
    if m == "cap_resists" or m == "auto_fix" then
        if isBlankDelta then
            local dFire = ((afterM.fireRes or 0) + (afterM.fireResOverCap or 0)) - ((baseM.fireRes or 0) + (baseM.fireResOverCap or 0))
            local dCold = ((afterM.coldRes or 0) + (afterM.coldResOverCap or 0)) - ((baseM.coldRes or 0) + (baseM.coldResOverCap or 0))
            local dLight = ((afterM.lightRes or 0) + (afterM.lightResOverCap or 0)) - ((baseM.lightRes or 0) + (baseM.lightResOverCap or 0))
            local dChaos = ((afterM.chaosRes or 0) + (afterM.chaosResOverCap or 0)) - ((baseM.chaosRes or 0) + (baseM.chaosResOverCap or 0))

            local liveFireDef = math.max(0, (refM.fireResMax or 75) - (refM.fireRes or 0))
            local liveColdDef = math.max(0, (refM.coldResMax or 75) - (refM.coldRes or 0))
            local liveLightDef = math.max(0, (refM.lightResMax or 75) - (refM.lightRes or 0))
            local liveChaosDef = isCI and 0 or math.max(0, (refM.chaosResMax or 75) - (refM.chaosRes or 0))

            local function res_gain(delta, liveDef, blankDef, liveW, blankW)
                if delta > 0 then
                    local liveClosed = math.min(delta, liveDef)
                    local blankExtra = math.max(0, math.min(delta, blankDef) - liveClosed)
                    return (liveClosed * liveW) + (blankExtra * blankW)
                elseif delta < 0 then
                    return delta * blankW
                end
                return 0.0
            end

            if m == "cap_resists" then
                local bFireDef = math.max(0, (baseM.fireResMax or 75) - (baseM.fireRes or 0))
                local bColdDef = math.max(0, (baseM.coldResMax or 75) - (baseM.coldRes or 0))
                local bLightDef = math.max(0, (baseM.lightResMax or 75) - (baseM.lightRes or 0))
                local bChaosDef = isCI and 0 or math.max(0, (baseM.chaosResMax or 75) - (baseM.chaosRes or 0))
                bonus = bonus
                    + res_gain(dFire, liveFireDef, bFireDef, 1.4, 0.55)
                    + res_gain(dCold, liveColdDef, bColdDef, 1.4, 0.55)
                    + res_gain(dLight, liveLightDef, bLightDef, 1.4, 0.55)
                    + (isCI and 0.0 or res_gain(dChaos, liveChaosDef, bChaosDef, 0.85, 0.30))
            else
                local liveChaosLow = isCI and 0 or math.max(0, 35 - (refM.chaosRes or 0))
                bonus = bonus
                    + res_gain(dFire, liveFireDef, 0, 0.75, 0.0)
                    + res_gain(dCold, liveColdDef, 0, 0.75, 0.0)
                    + res_gain(dLight, liveLightDef, 0, 0.75, 0.0)
                    + (isCI and 0.0 or res_gain(dChaos, liveChaosLow, 0, 0.40, 0.0))
            end
        else
            local defBeforeEle = math.max(0, (baseM.fireResMax or 75) - (baseM.fireRes or 0))
                + math.max(0, (baseM.coldResMax or 75) - (baseM.coldRes or 0))
                + math.max(0, (baseM.lightResMax or 75) - (baseM.lightRes or 0))
            local defAfterEle = math.max(0, (afterM.fireResMax or 75) - (afterM.fireRes or 0))
                + math.max(0, (afterM.coldResMax or 75) - (afterM.coldRes or 0))
                + math.max(0, (afterM.lightResMax or 75) - (afterM.lightRes or 0))
            local closedEle = defBeforeEle - defAfterEle
            if m == "cap_resists" then
                local defBeforeChaos = isCI and 0 or math.max(0, (baseM.chaosResMax or 75) - (baseM.chaosRes or 0))
                local defAfterChaos = isCI and 0 or math.max(0, (afterM.chaosResMax or 75) - (afterM.chaosRes or 0))
                bonus = bonus + (closedEle * 1.1) + ((defBeforeChaos - defAfterChaos) * 0.65)
            else
                local defBeforeChaosLow = isCI and 0 or math.max(0, 35 - (baseM.chaosRes or 0))
                local defAfterChaosLow = isCI and 0 or math.max(0, 35 - (afterM.chaosRes or 0))
                bonus = bonus + (closedEle * 0.60) + ((defBeforeChaosLow - defAfterChaosLow) * 0.35)
            end
        end
    end

    -- 2. Spirit headroom (fix_spirit / auto_fix)
    if m == "fix_spirit" or m == "auto_fix" then
        local dSpirit = isBlankDelta
            and ((afterM.spirit or 0) - (baseM.spirit or 0))
            or ((afterM.spiritUnreservedStrict or afterM.spiritUnreserved or afterM.spirit or 0)
                - (baseM.spiritUnreservedStrict or baseM.spiritUnreserved or baseM.spirit or 0))
        local refSpirit = (refM.spiritUnreservedStrict ~= nil) and refM.spiritUnreservedStrict or (refM.spiritUnreserved or 0)
        if m == "fix_spirit" then
            bonus = bonus + (dSpirit * ((refSpirit <= 15) and 1.6 or 0.9))
        elseif refSpirit < 0 then
            bonus = bonus + (dSpirit * 1.3)
        elseif refSpirit <= 15 then
            bonus = bonus + (dSpirit * 0.55)
        end
    end

    -- 3. Life/ES pool scaling (max_ehp)
    if m == "max_ehp" then
        local basePool = math.max(1, (isCI and 0 or (baseM.life or 0)) + (baseM.energyShield or 0))
        local afterPool = math.max(1, (isCI and 0 or (afterM.life or 0)) + (afterM.energyShield or 0))
        local poolPct = compute_pct_delta(basePool, afterPool)
        bonus = bonus + (poolPct * 0.45)
    end

    -- 4. Sustain recovery (fix_sustain / auto_fix)
    if m == "fix_sustain" or m == "auto_fix" then
        local refLife = math.max(200, refM.life or 0)
        local refEs = math.max(100, refM.energyShield or 0)
        local refMana = math.max(100, refM.mana or 0)
        local refLifeRegen = (refM.lifeRegenNet ~= nil) and refM.lifeRegenNet or (refM.lifeRegen or 0)
        local refManaNet = refM.manaSustainNet or 0
        local dLifeRegen = ((afterM.lifeRegenNet ~= nil) and afterM.lifeRegenNet or (afterM.lifeRegen or 0))
            - ((baseM.lifeRegenNet ~= nil) and baseM.lifeRegenNet or (baseM.lifeRegen or 0))
        local dLifeLeech = (afterM.lifeLeechRate or 0) - (baseM.lifeLeechRate or 0)
        local dManaNet = (afterM.manaSustainNet or 0) - (baseM.manaSustainNet or 0)
        local dEsRech = (afterM.esRechargeRate or 0) - (baseM.esRechargeRate or 0)
        local dEsRegen = (afterM.esRegenNet or 0) - (baseM.esRegenNet or 0)

        if m == "fix_sustain" then
            if not isCI then
                local lrMult = (refLifeRegen < 0) and 2.4 or ((refLifeRegen < refLife * 0.03) and 1.4 or 0.8)
                bonus = bonus + clamp_num((dLifeRegen / refLife) * 100.0 * 4.0 * lrMult, -35.0, 55.0)
                bonus = bonus + clamp_num((dLifeLeech / refLife) * 100.0 * 2.5, -25.0, 40.0)
            end
            local manaDenom = math.max(25.0, math.abs(refM.manaCostPerSec or 0), refMana * 0.08)
            local mnMult = (refManaNet < 0) and 2.0 or 0.9
            bonus = bonus + clamp_num((dManaNet / manaDenom) * 16.0 * mnMult, -35.0, 55.0)
            if isCI or (refM.energyShield or 0) >= 100 then
                bonus = bonus + clamp_num(((dEsRech / refEs) * 100.0 * 1.2) + ((dEsRegen / refEs) * 100.0 * 3.5), -25.0, 40.0)
            end
        else
            if (not isCI) and refLifeRegen < 0 then
                bonus = bonus + clamp_num((dLifeRegen / refLife) * 100.0 * 4.5, -25.0, 40.0)
                bonus = bonus + clamp_num((dLifeLeech / refLife) * 100.0 * 2.0, -15.0, 25.0)
            end
            if refManaNet < 0 then
                local manaDenom = math.max(25.0, math.abs(refManaNet))
                bonus = bonus + clamp_num((dManaNet / manaDenom) * 18.0, -25.0, 40.0)
            end
        end
    end

    -- 5. Boots Movement Speed deficit in auto_fix (< 25% MS)
    if m == "auto_fix" and slotName == "Boots" and (refM.moveSpeedPct or 0) < 25.0 then
        local dMs = (afterM.moveSpeedPct or 0) - (baseM.moveSpeedPct or 0)
        bonus = bonus + (dMs * 0.9)
    end

    return bonus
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
        or repType == "Quarterstaff"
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
    local offIsShield = is_shield_type(offType, offBase)

    local allowOffHand = false
    if isTwoHand then
        local allowLordOfTheWilds = lordOfTheWilds and repType == "Talisman" and offType == "Sceptre" and w2Item.rarity ~= "UNIQUE" and w2Item.rarity ~= "RELIC"
        local allowInstrumentsOfPower = instrumentsOfPower and repType == "Staff" and repBase.subType ~= "Warstaff" and offType == "Focus"
        local allowGiantsBlood = giantsBlood and offType ~= "Quiver" and (repType == "Two Hand Sword" or repType == "Two Hand Axe" or repType == "Two Hand Mace")
            and (offIsShield or offType == "Focus" or offType == "Sceptre"
                or (offBase.tags and offBase.tags.one_hand_weapon and offType ~= "Spear")
                or (offBase.tags and (offBase.tags.axe or offBase.tags.mace or offBase.tags.sword)))
        local allowArcaneArchery = arcaneArchery and repType == "Bow" and offType == "Wand"
        local allowQuiver = (repType == "Bow" and offType == "Quiver")
        allowOffHand = allowLordOfTheWilds or allowInstrumentsOfPower or allowGiantsBlood or allowQuiver or allowArcaneArchery
    else
        allowOffHand = (offIsShield or offType == "Focus" or offType == "Sceptre")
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

-- C5 fix: Count character-wide augment limits (including shared limitId like "AncientAugment")
-- parameterized by the active weapon set of excludeSlotName!
local function collect_equipped_augment_limits(b, excludeSlotName, excludeSlotName2)
    local counts = {}
    local ws = weapon_set_of_slot_name(excludeSlotName)
        or get_skill_group_weapon_set(b, ARC_BRIDGE.state.clearSkillIndex or b.mainSocketGroup or 1)
    local activeMainSlots = {
        weapon_slot_for_set("Weapon 1", ws),
        weapon_slot_for_set("Weapon 2", ws),
        "Helmet", "Body Armour", "Gloves", "Boots",
        "Amulet", "Ring 1", "Ring 2", "Ring 3", "Belt",
    }
    for _, sName in ipairs(activeMainSlots) do
        if sName ~= excludeSlotName and sName ~= excludeSlotName2 then
            local slot = b.itemsTab.slots[sName]
            local shownOk = true
            if slot and not slot.weaponSet and type(slot.shown) == "function" then
                local okSh, sh = pcall(slot.shown)
                if okSh and not sh then shownOk = false end
            end
            local it = slot and (not slot.inactive) and shownOk and slot.selItemId and b.itemsTab.items[slot.selItemId]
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

local function check_item_limit_blocker(b, item, targetSlotName)
    if not item then return nil, nil end
    local lim = opt_num(item.limit)
    if (not lim or lim < 1) and type(item.raw) == "string" then
        local m1 = item.raw:match("\nLimited to:%s*(%d+)") or item.raw:match("^Limited to:%s*(%d+)")
        if m1 then lim = tonumber(m1) end
    end
    if not lim or lim < 1 then return nil, nil end
    lim = math.floor(lim)

    local isTimeless = (item.type == "Jewel") and (
        (item.base and item.base.subType == "Timeless")
        or (type(item.raw) == "string" and (item.raw:find("Limited to: 1 Historic", 1, true) ~= nil or item.raw:find("\nHistoric", 1, true) ~= nil))
    )
    local candKey = isTimeless and "Historic" or (item.title or item.name or ""):lower()
    if candKey == "" then return nil, nil end

    local targetBase = (targetSlotName or ""):gsub(" Swap$", ""):gsub(" Set 3$", "")
    local targetWs = weapon_set_of_slot_name(targetSlotName)
    local clearWs = get_skill_group_weapon_set(b, ARC_BRIDGE.state.clearSkillIndex or b.mainSocketGroup or 1)
    local activeWs = targetWs or clearWs
    local matchedSlots = {}
    local seenBase = {}

    for sName, slot in pairs(b.itemsTab.slots or {}) do
        if sName ~= targetSlotName and not slot.inactive and slot.selItemId and slot.selItemId > 0 then
            local skipSlot = false
            if slot.nodeId and (not b.spec or not b.spec.allocNodes or not b.spec.allocNodes[slot.nodeId]) then
                skipSlot = true
            end
            if not skipSlot and not slot.weaponSet and type(slot.shown) == "function" then
                local okSh, shown = pcall(slot.shown)
                if okSh and not shown then skipSlot = true end
            end
            if not skipSlot then
                local sWs = weapon_set_of_slot_name(sName)
                if sWs ~= nil and sWs ~= activeWs then skipSlot = true end
            end
            if not skipSlot then
                local eq = b.itemsTab.items[slot.selItemId]
                if eq then
                    local eqIsTimeless = (eq.type == "Jewel") and (
                        (eq.base and eq.base.subType == "Timeless")
                        or (type(eq.raw) == "string" and (eq.raw:find("Limited to: 1 Historic", 1, true) ~= nil or eq.raw:find("\nHistoric", 1, true) ~= nil))
                    )
                    local eqKey = eqIsTimeless and "Historic" or (eq.title or eq.name or ""):lower()
                    if eqKey == candKey then
                        local sBase = sName:gsub(" Swap$", ""):gsub(" Set 3$", "")
                        if sBase ~= targetBase and not seenBase[sBase] then
                            seenBase[sBase] = true
                            matchedSlots[#matchedSlots + 1] = sName
                        end
                    end
                end
            end
        end
    end
    table.sort(matchedSlots)
    if #matchedSlots >= lim then
        if lim == 1 then
            return matchedSlots[1], "Limited to 1 — already equipped in " .. matchedSlots[1]
        end
        return matchedSlots[1], string.format("Limited to %d — already have %d equipped (%s)", lim, #matchedSlots, table.concat(matchedSlots, ", "))
    end
    return nil, nil
end

local function is_req_source_melee(b, reqSource)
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

local function compute_req_table_entry_req(reqSource, attr, out)
    local raw = opt_num(reqSource and reqSource[attr])
    if not raw or raw <= 0 then return 0 end
    if reqSource.source == "Item" then
        local isWep = reqSource.sourceItem and reqSource.sourceItem.base and (reqSource.sourceItem.base.weapon ~= nil)
        local mult = safe_num(
            isWep and (out and out.GlobalWeaponAttributeRequirements)
                or (out and out.GlobalItemAttributeRequirements),
            1.0
        )
        return math.floor(raw * mult)
    elseif reqSource.source == "Gem" then
        local mult = safe_num(out and out.GlobalGemAttributeRequirements, 1.0)
        return math.floor(raw * mult)
    end
    return math.floor(raw)
end

-- Real PoB2 swap breakpoint warnings & structured blocker/risk flags (Level, Candidate+Build Attr Reqs
-- via full requirementsTable with Gemling/Jarngreipr rules, Spirit, Resist Cap Breaks, Chaos Res drop,
-- Max Hit collapse, exact CalcSetup offhand compat, disabled main skill, LifeUnreserved <= 0,
-- ManaUnreserved < 0, uncastable Mana/Life/EternalLife skill costs, OOM cliff, Boots MS,
-- Spirit/+Max Totems value notes, Limited-to-N items & runes, Unparsed mods).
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

    local effBaseEnv = baseEnvOverride or ARC_BRIDGE.state.mainEnv

    -- 1. Level requirement blocker
    local reqLvl = safe_u32(item.requirements and item.requirements.level)
    local charLvl = safe_u32(b.characterLevel or 1)
    if reqLvl > charLvl then
        flags.hasLevelBlocker = true
        warnings[#warnings + 1] = string.format("Requires Level %d (you are Level %d)", reqLvl, charLvl)
    end

    -- 2. General Limited to: N item check + pre-socketed limited Rune/Idol overcap check
    local dupSlot, dupMsg = check_item_limit_blocker(b, item, slotName)
    if dupSlot then
        flags.hasLimitBlocker = true
        warnings[#warnings + 1] = dupMsg or ("Limited to 1 — already equipped in " .. dupSlot)
    end
    local unequipsOff, _, offMsg = check_weapon1_offhand_compat(b, item, slotName, swapEnv)
    if type(item.runes) == "table" and #item.runes > 0 then
        local offExcl = (unequipsOff and type(slotName) == "string" and slotName:match("^Weapon 1"))
            and slotName:gsub("^Weapon 1", "Weapon 2") or nil
        local eqAugCounts = collect_equipped_augment_limits(b, slotName, offExcl)
        local candAugCounts = {}
        local warnedLimitKey = {}
        for _, rn in ipairs(item.runes) do
            if type(rn) == "string" and rn ~= "" and rn ~= "None" then
                local lkey, lim = rune_limit_key(b, item, rn)
                if lim and lim > 0 then
                    candAugCounts[lkey] = (candAugCounts[lkey] or 0) + 1
                    local totalCount = (eqAugCounts[lkey] or 0) + candAugCounts[lkey]
                    if totalCount > lim and not warnedLimitKey[lkey] then
                        warnedLimitKey[lkey] = true
                        flags.hasLimitBlocker = true
                        warnings[#warnings + 1] = string.format(
                            "Augment limit exceeded: %s (Limited to %d; would equip %d)",
                            rn, math.floor(lim), totalCount
                        )
                    end
                end
            end
        end
    end

    -- 3. Attribute requirements (Candidate's OWN post-swap reqs + full requirementsTable with Gemling/Jarngreipr rules)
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
                have = newMetrics.str or 0, req = newMetrics.reqStr or 0,
                baseHave = baseMetrics.str or 0, baseReq = baseMetrics.reqStr or 0,
                candRaw = safe_u32(item.requirements and (item.requirements.strMod or item.requirements.str)),
            },
            {
                key = "Dex", label = "Dex",
                have = newMetrics.dex or 0, req = newMetrics.reqDex or 0,
                baseHave = baseMetrics.dex or 0, baseReq = baseMetrics.reqDex or 0,
                candRaw = safe_u32(item.requirements and (item.requirements.dexMod or item.requirements.dex)),
            },
            {
                key = "Int", label = "Int",
                have = newMetrics.intel or 0, req = newMetrics.reqInt or 0,
                baseHave = baseMetrics.intel or 0, baseReq = baseMetrics.reqInt or 0,
                candRaw = safe_u32(item.requirements and (item.requirements.intMod or item.requirements.int)),
            },
        }
        local warnedCandByAttr = {}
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
            if candReq > candEffHave then
                flags.hasAttrBlocker = true
                warnedCandByAttr[ac.key] = true
                warnings[#warnings + 1] = string.format(
                    "Cannot equip: short -%d %s for this item (have %d / need %d)",
                    candReq - candEffHave, ac.label, candEffHave, candReq
                )
            end
        end

        -- 3b. Full requirementsTable scan (prevents Gemling/Jarngreipr highest-req entries from hiding real item/gem blockers!)
        if swapEnv and type(swapEnv.requirementsTable) == "table" then
            local baseDefByEntry = nil
            local baseReqTable = effBaseEnv and type(effBaseEnv.requirementsTable) == "table" and effBaseEnv.requirementsTable or nil
            if baseReqTable then
                baseDefByEntry = {}
                local bModDB = effBaseEnv.player and effBaseEnv.player.modDB
                local bIgnore = bModDB and bModDB:Flag(nil, "IgnoreAttributeRequirements") or false
                local bGemHigh = bModDB and bModDB:Flag(nil, "GemAttributeRequirementsSatisfiedByHighestAttribute") or false
                local bStrMelee = bModDB and bModDB:Flag(nil, "StrengthSatisfiesMeleeWeaponsAndSkills") or false
                local bHaveMap = { Str = baseMetrics.str or 0, Dex = baseMetrics.dex or 0, Int = baseMetrics.intel or 0 }
                for _, bSrc in ipairs(baseReqTable) do
                    if type(bSrc) == "table" then
                        local bKey1, bKey2 = nil, nil
                        if bSrc.source == "Item" then
                            bKey1 = "Item:" .. tostring(bSrc.sourceSlot or "")
                        elseif bSrc.source == "Gem" then
                            bKey1 = bSrc.sourceGem
                            if bSrc.sourceGem then
                                bKey2 = "Gem:" .. tostring(bSrc.sourceGem.nameSpec or "") .. ":" .. tostring(bSrc.sourceGem.level or "")
                            end
                        elseif bSrc.source == "Support Gems" then
                            bKey1 = "Support Gems"
                        end
                        local bIsMelee = is_req_source_melee(b, bSrc)
                        local defRec = { Str = 0, Dex = 0, Int = 0 }
                        if not bIgnore then
                            for _, attr in ipairs({ "Str", "Dex", "Int" }) do
                                local bReq = compute_req_table_entry_req(bSrc, attr, baseOut)
                                if bReq > 0 then
                                    local bEffHave = bHaveMap[attr]
                                    if bGemHigh and (bSrc.source == "Gem" or bSrc.source == "Support Gems") then
                                        bEffHave = highestBaseAttr
                                    end
                                    if bStrMelee and attr ~= "Str" and bIsMelee then
                                        bEffHave = math.max(bEffHave, bHaveMap.Str)
                                    end
                                    if bReq > bEffHave then
                                        defRec[attr] = bReq - bEffHave
                                    end
                                end
                            end
                        end
                        if bKey1 ~= nil then baseDefByEntry[bKey1] = defRec end
                        if bKey2 ~= nil and baseDefByEntry[bKey2] == nil then baseDefByEntry[bKey2] = defRec end
                    end
                end
            end

            local newHaveMap = { Str = newMetrics.str or 0, Dex = newMetrics.dex or 0, Int = newMetrics.intel or 0 }
            local baseReqFallback = { Str = baseMetrics.reqStr or 0, Dex = baseMetrics.reqDex or 0, Int = baseMetrics.reqInt or 0 }
            local baseHaveMap = { Str = baseMetrics.str or 0, Dex = baseMetrics.dex or 0, Int = baseMetrics.intel or 0 }
            local worstByAttr = {}

            for _, reqSrc in ipairs(swapEnv.requirementsTable) do
                if type(reqSrc) == "table" then
                    local isCandEntry = (reqSrc.source == "Item" and (reqSrc.sourceItem == item or reqSrc.sourceSlot == slotName))
                    local srcIsMelee = is_req_source_melee(b, reqSrc)
                    local baseRec = nil
                    if not isCandEntry and baseDefByEntry then
                        if reqSrc.source == "Item" then
                            baseRec = baseDefByEntry["Item:" .. tostring(reqSrc.sourceSlot or "")]
                        elseif reqSrc.source == "Gem" then
                            baseRec = (reqSrc.sourceGem and baseDefByEntry[reqSrc.sourceGem])
                                or (reqSrc.sourceGem and baseDefByEntry["Gem:" .. tostring(reqSrc.sourceGem.nameSpec or "") .. ":" .. tostring(reqSrc.sourceGem.level or "")])
                        elseif reqSrc.source == "Support Gems" then
                            baseRec = baseDefByEntry["Support Gems"]
                        end
                    end
                    for _, attr in ipairs({ "Str", "Dex", "Int" }) do
                        if not (isCandEntry and warnedCandByAttr[attr]) then
                            local reqVal = compute_req_table_entry_req(reqSrc, attr, newOut)
                            if reqVal > 0 then
                                local effHave = newHaveMap[attr]
                                if gemHighestAttr and (reqSrc.source == "Gem" or reqSrc.source == "Support Gems") then
                                    effHave = highestNewAttr
                                end
                                if strSatisfiesMelee and attr ~= "Str" and srcIsMelee then
                                    effHave = math.max(effHave, newHaveMap.Str)
                                end
                                if reqVal > effHave then
                                    local deficit = reqVal - effHave
                                    local baseDeficit = 0
                                    if not isCandEntry then
                                        if baseRec then
                                            baseDeficit = baseRec[attr] or 0
                                        elseif not baseDefByEntry then
                                            local bEffH = baseHaveMap[attr]
                                            if gemHighestAttr and (reqSrc.source == "Gem" or reqSrc.source == "Support Gems") then
                                                bEffH = highestBaseAttr
                                            end
                                            if strSatisfiesMelee and attr ~= "Str" and srcIsMelee then
                                                bEffH = math.max(bEffH, baseHaveMap.Str)
                                            end
                                            baseDeficit = math.max(0, baseReqFallback[attr] - bEffH)
                                        end
                                    end
                                    if isCandEntry or deficit > baseDeficit then
                                        local prevW = worstByAttr[attr]
                                        if not prevW or deficit > prevW.deficit then
                                            worstByAttr[attr] = {
                                                deficit = deficit,
                                                have = effHave,
                                                req = reqVal,
                                                src = reqSrc,
                                                isCand = isCandEntry,
                                            }
                                        end
                                    end
                                end
                            end
                        end
                    end
                end
            end

            for _, attr in ipairs({ "Str", "Dex", "Int" }) do
                local w = worstByAttr[attr]
                if w then
                    flags.hasAttrBlocker = true
                    if w.isCand then
                        warnings[#warnings + 1] = string.format(
                            "Cannot equip: short -%d %s for this item (have %d / need %d)",
                            w.deficit, attr, w.have, w.req
                        )
                    else
                        warnings[#warnings + 1] = string.format(
                            "Short -%d %s for %s (have %d / need %d)",
                            w.deficit, attr, req_source_label(w.src), w.have, w.req
                        )
                    end
                end
            end
        else
            -- Fallback when requirementsTable is absent: build-wide post-swap ReqStr/Dex/Int
            for _, ac in ipairs(attrChecks) do
                local srcObj = newOut and newOut["Req" .. ac.key .. "Item"]
                local isSameCandSource = warnedCandByAttr[ac.key] and srcObj and srcObj.source == "Item" and srcObj.sourceItem == item
                if not isSameCandSource and ac.req > 0 then
                    local effHave = ac.have
                    local effBaseHave = ac.baseHave
                    if gemHighestAttr and srcObj and (srcObj.source == "Gem" or srcObj.source == "Support Gems") then
                        effHave = highestNewAttr
                        effBaseHave = highestBaseAttr
                    end
                    if strSatisfiesMelee and ac.key ~= "Str" and srcObj and is_req_source_melee(b, srcObj) then
                        effHave = math.max(effHave, newMetrics.str or 0)
                        effBaseHave = math.max(effBaseHave, baseMetrics.str or 0)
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
        local effCap = math.min(rc.bCap, rc.nCap)
        if rc.bVal >= rc.bCap and rc.nVal < effCap then
            flags.breaksResistCap = true
            local capDeficit = effCap - rc.nVal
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
        local alreadyWarnedChaosCap = (baseMetrics.chaosRes >= baseMetrics.chaosResMax and newMetrics.chaosRes < math.min(baseMetrics.chaosResMax, newMetrics.chaosResMax))
        if chaosDelta <= -20 and not alreadyWarnedChaosCap then
            warnings[#warnings + 1] = "Chaos Res drops " .. tostring(math.floor(chaosDelta)) .. "%"
        end
    end

    -- 6. Weapon 1 / Weapon 2 offhand compatibility (mirrors CalcSetup.lua:1264-1296 1:1!)
    if unequipsOff then
        flags.unequipsOffhand = true
        if offMsg then
            warnings[#warnings + 1] = offMsg
        end
    end

    -- 7. Disabled main skill detection (weapon mismatch / disableReason / DPS collapses to 0)
    local mainSkillNew = swapEnv and swapEnv.player and swapEnv.player.mainSkill
    local disableReason = mainSkillNew and mainSkillNew.disableReason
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

    -- 8. Unreserved Life <= 0, Unreserved Mana < 0, Uncastable Skill Resource Costs (Mana / Life / EternalLife), and OOM Cliff
    local newLifeUnres = safe_num(newOut and newOut.LifeUnreserved, newMetrics.life)
    local baseLifeUnres = safe_num(baseOut and baseOut.LifeUnreserved, baseMetrics.life)
    if newOut and newOut.LifeUnreserved ~= nil then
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
    -- 8a. Main skill ManaCost > ManaCostPayablePool (uncastable Mana cost)
    local newManaCost = safe_num(newOut and newOut.ManaCost, 0)
    local baseManaCost = safe_num(baseOut and baseOut.ManaCost, 0)
    local newPayable = (newOut and newOut.ManaCostPayablePool ~= nil)
        and safe_num(newOut.ManaCostPayablePool, newManaUnres)
        or newManaUnres
    local basePayable = (baseOut and baseOut.ManaCostPayablePool ~= nil)
        and safe_num(baseOut.ManaCostPayablePool, baseManaUnres)
        or baseManaUnres
    if newManaCost > 0 and newManaCost > newPayable then
        local newManaCostDef = newManaCost - newPayable
        local baseManaCostDef = math.max(0, baseManaCost - basePayable)
        if baseManaCostDef <= 0 or newManaCostDef > baseManaCostDef + 0.01 then
            flags.hasManaBlocker = true
            warnings[#warnings + 1] = string.format(
                "Main skill uncastable: Mana cost %d exceeds payable Mana pool %d",
                math.floor(newManaCost + 0.5), math.floor(newPayable + 0.5)
            )
        end
    end
    -- 8b. Main skill LifeCost >= LifeUnreserved (Blood Magic / Blood Mage uncastable) & Lich EternalLife
    local newLifeCost = safe_num(newOut and newOut.LifeCost, 0)
    local baseLifeCost = safe_num(baseOut and baseOut.LifeCost, 0)
    if newLifeCost > 0 and newLifeCost >= newLifeUnres then
        local baseLifeBlocked = (baseLifeCost > 0 and baseLifeCost >= baseLifeUnres)
        if (not baseLifeBlocked) or ((newLifeCost - newLifeUnres) > (baseLifeCost - baseLifeUnres) + 0.01) then
            flags.disablesMainSkill = true
            warnings[#warnings + 1] = string.format(
                "Main skill uncastable: Life cost %d meets/exceeds unreserved Life %d",
                math.floor(newLifeCost + 0.5), math.floor(newLifeUnres + 0.5)
            )
        end
    end
    local newHasEternal = modDB and modDB:Flag(nil, "EternalLife") == true
    local newEsVal = safe_num(newOut and newOut.EnergyShield, newMetrics.energyShield or 0)
    if newHasEternal and newLifeCost > 0 and newEsVal > 0 then
        local baseModDB = effBaseEnv and effBaseEnv.player and effBaseEnv.player.modDB
        local baseHasEternal = baseModDB and baseModDB:Flag(nil, "EternalLife") == true
        local baseEsVal = safe_num(baseOut and baseOut.EnergyShield, baseMetrics.energyShield or 0)
        local baseEternalBlocked = baseHasEternal and baseLifeCost > 0 and baseEsVal > 0
        if not baseEternalBlocked then
            flags.disablesMainSkill = true
            warnings[#warnings + 1] = "Main skill uncastable: Eternal Life prevents paying Life cost while you have Energy Shield"
        end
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

-- C5 fix: Two-handed bases (including Spell Staves with base.weapon == nil) get 2 natural sockets,
-- and Darkness Enthroned (socketedAugmentTypeOverride) reports its actual itemSocketCount!
local function max_natural_sockets(b, item)
    if not item or not item.base then return 0 end
    local okT, baseType = pcall(function() return item:GetSocketedAugmentTypes() end)
    if not okT or not baseType then return 0 end
    if item.socketedAugmentTypeOverride then
        return safe_u32(item.itemSocketCount)
    end
    local t = item.type or ""
    if t == "Body Armour" or t == "Staff" or t == "Quarterstaff" then return 2 end
    if item.base.tags and item.base.tags.twohand then return 2 end
    if item.base.weapon then
        local wInfo = b.data and b.data.weaponTypeInfo and b.data.weaponTypeInfo[t]
        if wInfo and not wInfo.oneHand then return 2 end
        return 1
    end
    if t == "Helmet" or t == "Gloves" or t == "Boots" or is_shield_type(t, item.base) or t == "Focus" or t == "Wand" or t == "Sceptre" then
        return 1
    end
    return 0
end

local function effective_rune_level_req(runeName, rawLvl, augType, lim)
    local lv = safe_u32(rawLvl or 0)
    if lv > 0 then return lv end
    if type(runeName) == "string" then
        if runeName:match("^Perfect ") then return 50 end
        if runeName:match("^Greater ") then return 30 end
        if augType == "Idol" or runeName:find("Idol", 1, true) then
            return (lim and lim > 0) and 50 or 30
        end
    elseif augType == "Idol" then
        return (lim and lim > 0) and 50 or 30
    end
    return lv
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

-- C5 + v7.2 P1-3 + v8.2 Fair Compare Apples-to-Apples fix:
-- Gathers BOTH runeData[baseType] and runeData[specificType], checks truthy canSocketIn* flags,
-- enforces SocketedSoulCoresOnly/SocketedRunesOnly, tracks limitId, AND when fairOpts is supplied:
-- restricts candidates to standard unlimited craftable Runes up to fairOpts.maxRuneLevelReq PLUS
-- the equipped item's own exact runes (fairOpts.equippedRuneSet) — NEVER cheating with multi-Divine
-- pinnacle/limited boss runes (Thane Myrk's, Saqawal's, Farrul's, etc.) the player does not own!
local function list_applicable_runes(b, item, charLevel, runesAndSoulCoresOnly, allowLowLevelSoulCores, fairOpts)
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
    local eqExactEntries = {}
    local soulCoreTypes = item.socketedSoulCoreTypes or {}
    local eqRuneSet = (type(fairOpts) == "table" and type(fairOpts.equippedRuneSet) == "table") and fairOpts.equippedRuneSet or nil
    local fairMaxLvl = (type(fairOpts) == "table" and opt_num(fairOpts.maxRuneLevelReq)) or nil
    local fairAllowSoulCores = (type(fairOpts) == "table" and fairOpts.allowSoulCores == true)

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

            reqLvl = effective_rune_level_req(runeName, reqLvl, augType, lim)
            local isEquippedMatch = (eqRuneSet ~= nil and eqRuneSet[runeName] == true)
            if not isEquippedMatch and (isSocketBound or runeName == "Masterwork Rune" or runeName == "Aldur's Legacy") then
                -- Never recommend unobtainable socket-bound Aldur runes or non-combat crafting runes
                eligible = false
            elseif fairOpts ~= nil and not isEquippedMatch then
                -- True apples-to-apples Fair Compare: forbid limit > 0 pinnacle/boss runes and cap tier!
                if lim > 0 then
                    eligible = false
                elseif augType == "SoulCore" and onlyAugType ~= "SoulCore" and not fairAllowSoulCores then
                    eligible = false
                elseif fairMaxLvl ~= nil and reqLvl > fairMaxLvl then
                    eligible = false
                end
            elseif augType == "SoulCore" and onlyAugType ~= "SoulCore" and not allowLowLevelSoulCores and charLevel < 45 then
                -- P1-3: Gate SoulCore entries to charLevel >= 45 unless equipped item already uses a Soul Core
                eligible = false
            end

            local typeOk = ((not runesAndSoulCoresOnly) or isEquippedMatch or (augType == "Rune" or augType == "SoulCore"))
                and ((not onlyAugType) or (augType == onlyAugType))
            if eligible and typeOk and reqLvl <= charLevel and #lines > 0 then
                local summary = table.concat(lines, " / ")
                local tpl = summary:lower():gsub("%d+%.?%d*", "#")
                local lKey = limitId or runeName
                local limTag = (lim > 0) and ("L:" .. lKey) or "U"
                local groupKey = augType .. "|" .. limTag .. "|" .. tpl
                local entryObj = {
                    name = runeName,
                    augmentType = augType,
                    limit = lim,
                    limitKey = lKey,
                    isSocketBound = isSocketBound,
                    levelReq = reqLvl,
                    modSummary = summary,
                    numScore = numScore,
                }
                if isEquippedMatch then
                    eqExactEntries[runeName] = entryObj
                else
                    local prev = bestByTemplate[groupKey]
                    if not prev or numScore > prev.numScore or (numScore == prev.numScore and reqLvl < prev.levelReq) then
                        bestByTemplate[groupKey] = entryObj
                    end
                end
            end
        end
    end

    local out = {}
    local seenNames = {}
    for _, v in pairs(eqExactEntries) do
        out[#out + 1] = v
        seenNames[v.name] = true
    end
    for _, v in pairs(bestByTemplate) do
        if not seenNames[v.name] then
            out[#out + 1] = v
        end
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
    local rawLifeUnres = rawOut and opt_num(rawOut.LifeUnreserved)
    local life = (rawLifeUnres and rawLifeUnres > 0) and rawLifeUnres or math.max(0, safe_num(m and m.life, 0))
    local es = math.max(0, safe_num(m and m.energyShield, 0))
    local ward = math.max(0, safe_num(m and m.ward, safe_num(rawOut and rawOut.Ward, 0)))
    local sharedMoM = safe_num(rawOut and rawOut.sharedMindOverMatter, 0)
    local hasSharedMoM = (sharedMoM > 0)
        or (rawOut and rawOut.OnlySharedMindOverMatter == true)
        or ((rawOut == nil) and (m and m.hasMoM == true))
    local ebProtectsMana = (rawOut and rawOut.EnergyShieldProtectsMana == true) or false
    local manaUnres = math.max(0, safe_num(
        m and m.manaUnreserved,
        safe_num(rawOut and rawOut.ManaUnreserved, safe_num(m and m.mana, 0))
    ))
    local momPool = 0
    local directEs = es
    if ebProtectsMana then
        -- Under Eldritch Battery (EnergyShieldProtectsMana), ES protects Mana, not Life directly.
        directEs = 0
        local sourcePool = manaUnres + es
        if sharedMoM > 0 then
            local momFrac = math.max(0, math.min(1, sharedMoM / 100))
            momPool = (momFrac >= 0.999) and sourcePool or math.min(sourcePool, life * momFrac / (1 - momFrac))
        elseif hasSharedMoM then
            momPool = sourcePool
        end
    else
        if sharedMoM > 0 then
            local momFrac = math.max(0, math.min(1, sharedMoM / 100))
            momPool = (momFrac >= 0.999) and manaUnres or math.min(manaUnres, life * momFrac / (1 - momFrac))
        elseif hasSharedMoM then
            momPool = manaUnres
        end
    end
    return math.max(1, life + directEs + momPool + ward)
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
        if crossWeaponSet then
            local wsBaseOv = { weaponSet = slotWs }
            if wsSkillIdx then wsBaseOv.mainSocketGroup = wsSkillIdx end
            local bOutWs, bEnvWs = run_calc_with_env(b, wsBaseOv, useFull, false)
            if bOutWs then
                effBaseOut = bOutWs
                effBaseEnv = bEnvWs or effBaseEnv
                effBaseMetrics = extract_output_metrics(bOutWs, bEnvWs or ARC_BRIDGE.state.mainEnv)
            end
        end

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

        if isBuffItem and slotObj then
            slotObj.active = true
            if curItem and not prevActive then
                local bOutAct, bEnvAct = run_calc_with_env(b, {}, useFull, false)
                if bOutAct then
                    effBaseOut = bOutAct
                    effBaseEnv = bEnvAct or effBaseEnv
                    effBaseMetrics = extract_output_metrics(bOutAct, bEnvAct or ARC_BRIDGE.state.mainEnv)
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

    local newMetrics = extract_output_metrics(newOut, swapEnv or ARC_BRIDGE.state.mainEnv)

    -- v8.0: Boss evaluation respects Weapon Set I/II cleanly (including Weapon 1 Swap / Weapon 2 Swap!)
    local bossDelta, bossPct = nil, nil
    if bossBaseDps and bossBaseDps > 0.1 and bossIdx then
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
                if baseBossForDelta and baseBossForDelta > 0.1 then
                    bossDelta = round_n(bEval.dps - baseBossForDelta, 1)
                    bossPct = compute_pct_delta(baseBossForDelta, bEval.dps)
                end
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
    flags.isDefensiveOffhand = (is_shield_type(itemType, item.base) or itemType == "Focus" or itemType == "Sceptre")
    flags.isBoots = (slotName == "Boots")
    flags.moveSpeedDeltaPct = moveSpeedDeltaPct
    flags.effEhpFallbackPct = effEhpFallbackPct

    local verdict, composite, tradeoffWarning = grade_delta(dpsPct, bossPct, ehpPct, worstPct, slotName, flags)
    if tradeoffWarning then
        warnings[#warnings + 1] = tradeoffWarning
    end

    -- P1-1: Flask & Charm active-buff / unconditional recovery-duration notes & verdicts
    if isBuffItem then
        table.insert(warnings, 1, "Active buff effect (while triggered/active)")
        local flaskRecPct = nil
        local flaskUsesDelta = 0
        if item.type == "Flask" and item.flaskData then
            local newRec = safe_num(item.flaskData.lifeTotal, 0) + safe_num(item.flaskData.manaTotal, 0)
            local newUses = safe_num(item.flaskData.chargesMax, 0) / math.max(1, safe_num(item.flaskData.chargesUsed, 1))
            if curItem and curItem.flaskData then
                local baseRec = safe_num(curItem.flaskData.lifeTotal, 0) + safe_num(curItem.flaskData.manaTotal, 0)
                local baseUses = safe_num(curItem.flaskData.chargesMax, 0) / math.max(1, safe_num(curItem.flaskData.chargesUsed, 1))
                flaskRecPct = compute_pct_delta(baseRec, newRec)
                flaskUsesDelta = newUses - baseUses
                warnings[#warnings + 1] = string.format(
                    "Recovery: %d → %d (%+.0f%%) · Uses: %.1f → %.1f",
                    math.floor(baseRec + 0.5), math.floor(newRec + 0.5), flaskRecPct, baseUses, newUses
                )
            else
                warnings[#warnings + 1] = string.format(
                    "Recovery: %d · Uses: %.1f",
                    math.floor(newRec + 0.5), newUses
                )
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
            else
                warnings[#warnings + 1] = string.format(
                    "Duration: %.1fs · Uses: %.1f",
                    newDur, newUses
                )
            end
        end

        if verdict ~= "BLOCKED" then
            local hasStatDelta = (math.abs(dpsPct) >= 0.1)
                or (math.abs(ehpPct) >= 0.1)
                or (math.abs(worstPct) >= 0.1)
                or (newMetrics.fireRes ~= effBaseMetrics.fireRes)
                or (newMetrics.coldRes ~= effBaseMetrics.coldRes)
                or (newMetrics.lightRes ~= effBaseMetrics.lightRes)
                or (newMetrics.chaosRes ~= effBaseMetrics.chaosRes)
            if hasStatDelta then
                if flaskRecPct ~= nil and flaskRecPct <= -25.0 and math.abs(dpsPct) < 2.0 and math.abs(ehpPct) < 2.0 then
                    verdict = "DOWNGRADE"
                    composite = round_n(math.min(composite, flaskRecPct * 0.5), 2)
                elseif verdict ~= "DOWNGRADE" then
                    verdict = "ACTIVE_BUFF"
                end
            elseif flaskRecPct ~= nil then
                if flaskRecPct <= -15.0 then
                    verdict = "DOWNGRADE"
                    composite = round_n(math.min(composite, flaskRecPct * 0.5), 2)
                else
                    verdict = "UTILITY"
                    composite = round_n(math.max(composite, flaskRecPct * 0.5 + flaskUsesDelta * 3.0), 2)
                end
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
    local lifeRegenNetDelta = round_n(
        ((newMetrics.lifeRegenNet ~= nil) and newMetrics.lifeRegenNet or (newMetrics.lifeRegen or 0))
        - ((effBaseMetrics.lifeRegenNet ~= nil) and effBaseMetrics.lifeRegenNet or (effBaseMetrics.lifeRegen or 0)),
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
        lifeRegenNetDelta = lifeRegenNetDelta,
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

local VERDICT_TIER = {
    UPGRADE = 5,
    DPS_UPGRADE = 4,
    SURVIVAL_UPGRADE = 4,
    ACTIVE_BUFF = 4,
    SIDEGRADE = 3,
    UTILITY = 3,
    DOWNGRADE = 2,
    BLOCKED = 1,
}

local function is_better_slot_eval(cand, best)
    if not best then return true end
    local cTier = VERDICT_TIER[cand.verdict] or 0
    local bTier = VERDICT_TIER[best.verdict] or 0
    if cTier ~= bTier then return cTier > bTier end
    return (cand.compositeScore or -1e9) > (best.compositeScore or -1e9)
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
        return catId, FAIR_CATALYST_DESCRIPTORS[catId], math.min(50, catQ)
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
        local bestMeta = {}
        for modId, mDef in pairs(b.data.itemMods.Item) do
            if type(mDef) == "table" and type(mDef.modTags) == "table" and #mDef.modTags > 0 then
                local isSingle = (#mDef == 1)
                local isJewel = false
                if type(mDef.weightKey) == "table" then
                    for wi, wk in ipairs(mDef.weightKey) do
                        if (wk == "ring" or wk == "amulet") and (not mDef.weightVal or (mDef.weightVal[wi] or 0) > 0) then
                            isJewel = true
                            break
                        end
                    end
                end
                local prio = (isSingle and isJewel and 4) or (isJewel and 3) or (isSingle and 2) or 1
                local tagCnt = #mDef.modTags
                local idStr = tostring(modId)
                for _, ln in ipairs(mDef) do
                    if type(ln) == "string" and ln ~= "" then
                        local k = normalize_mod_tag_key(ln)
                        if k ~= "" then
                            local prev = bestMeta[k]
                            local better = (not prev)
                                or (prio > prev.prio)
                                or (prio == prev.prio and tagCnt < prev.tagCnt)
                                or (prio == prev.prio and tagCnt == prev.tagCnt and idStr < prev.idStr)
                            if better then
                                bestMeta[k] = { prio = prio, tagCnt = tagCnt, idStr = idStr }
                                cache[k] = mDef.modTags
                            end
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
        b = b,
        simItem = simItem,
        baseOut = effBaseOut,
        baseSlot = (slotName or ""):gsub(" Swap$", ""):gsub(" Set 3$", ""),
        isWep = isWep,
        candIsMelee = candIsMelee,
        isCI = isCI,
        ignoreAttrReq = modDB and modDB:Flag(nil, "IgnoreAttributeRequirements") or false,
        gemHighestAttr = modDB and modDB:Flag(nil, "GemAttributeRequirementsSatisfiedByHighestAttribute") or false,
        strSatisfiesMelee = modDB and modDB:Flag(nil, "StrengthSatisfiesMeleeWeaponsAndSkills") or false,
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
        local effCap = math.min(rc.bCap, rc.nCap)
        if rc.b >= rc.bCap and rc.n < effCap then
            resBroken = true
            resDeficit = resDeficit + (effCap - rc.n)
        elseif rc.below and rc.b < rc.bCap and (rc.n - rc.b) <= -10 then
            resBroken = true
            resDeficit = resDeficit + math.max(0, rc.b - rc.n)
        end
    end
    if resBroken then
        penalty = penalty - 45.0 - (resDeficit * 1.5)
    end

    -- 2. Attribute blocker priority (live simItem.requirements + Gemling & Jarngreipr rules!)
    if not ctx.ignoreAttrReq then
        local mult = safe_num(
            ctx.isWep and (out and out.GlobalWeaponAttributeRequirements)
                or (out and out.GlobalItemAttributeRequirements),
            1.0
        )
        local reqs = ctx.simItem and ctx.simItem.requirements
        local candRawStr = safe_u32(reqs and (reqs.strMod or reqs.str))
        local candRawDex = safe_u32(reqs and (reqs.dexMod or reqs.dex))
        local candRawInt = safe_u32(reqs and (reqs.intMod or reqs.int))
        local highNew = math.max(nm.str or 0, nm.dex or 0, nm.intel or 0)
        local highBase = math.max(bm.str or 0, bm.dex or 0, bm.intel or 0)
        local attrDeficit = 0
        local aList = {
            { k = "Str", have = nm.str or 0, req = nm.reqStr or 0, bHave = bm.str or 0, bReq = bm.reqStr or 0, cRaw = candRawStr },
            { k = "Dex", have = nm.dex or 0, req = nm.reqDex or 0, bHave = bm.dex or 0, bReq = bm.reqDex or 0, cRaw = candRawDex },
            { k = "Int", have = nm.intel or 0, req = nm.reqInt or 0, bHave = bm.intel or 0, bReq = bm.reqInt or 0, cRaw = candRawInt },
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
            if ctx.strSatisfiesMelee and ac.k ~= "Str" and srcObj and is_req_source_melee(ctx.b, srcObj) then
                effHave = math.max(effHave, nm.str or 0)
                effBaseHave = math.max(effBaseHave, bm.str or 0)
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

    -- 4. Mana blocker priority (Unreserved Mana < 0 or ManaCost > ManaCostPayablePool)
    local newManaUnres = (out and out.ManaUnreserved ~= nil)
        and safe_num(out.ManaUnreserved, nm.mana or 0)
        or safe_num(nm.manaUnreserved, nm.mana or 0)
    local baseManaUnres = (ctx.baseOut and ctx.baseOut.ManaUnreserved ~= nil)
        and safe_num(ctx.baseOut.ManaUnreserved, bm.mana or 0)
        or safe_num(bm.manaUnreserved, bm.mana or 0)
    if newManaUnres < 0 and (baseManaUnres >= 0 or newManaUnres < baseManaUnres) then
        penalty = penalty - 90.0 - (math.abs(newManaUnres) * 0.5)
    end
    local newManaCost = safe_num(out and out.ManaCost, 0)
    local baseManaCost = safe_num(ctx.baseOut and ctx.baseOut.ManaCost, 0)
    local newPayable = (out and out.ManaCostPayablePool ~= nil)
        and safe_num(out.ManaCostPayablePool, newManaUnres)
        or newManaUnres
    local basePayable = (ctx.baseOut and ctx.baseOut.ManaCostPayablePool ~= nil)
        and safe_num(ctx.baseOut.ManaCostPayablePool, baseManaUnres)
        or baseManaUnres
    if newManaCost > 0 and newManaCost > newPayable then
        local newManaCostDef = newManaCost - newPayable
        local baseManaCostDef = math.max(0, baseManaCost - basePayable)
        if baseManaCostDef <= 0 or newManaCostDef > baseManaCostDef + 0.01 then
            penalty = penalty - 90.0 - (newManaCostDef * 0.5)
        end
    end

    -- 5. Life blocker priority (Unreserved Life <= 0 or LifeCost >= LifeUnreserved)
    local newLifeUnres = safe_num(out and out.LifeUnreserved, nm.life or 0)
    local baseLifeUnres = safe_num(ctx.baseOut and ctx.baseOut.LifeUnreserved, bm.life or 0)
    if out and out.LifeUnreserved ~= nil then
        if newLifeUnres <= 0 and baseLifeUnres > 0 then
            penalty = penalty - 100.0 - (math.abs(newLifeUnres) * 0.5)
        end
    end
    local newLifeCost = safe_num(out and out.LifeCost, 0)
    local baseLifeCost = safe_num(ctx.baseOut and ctx.baseOut.LifeCost, 0)
    if newLifeCost > 0 and newLifeCost >= newLifeUnres then
        local baseLifeBlocked = (baseLifeCost > 0 and baseLifeCost >= baseLifeUnres)
        if (not baseLifeBlocked) or ((newLifeCost - newLifeUnres) > (baseLifeCost - baseLifeUnres) + 0.01) then
            penalty = penalty - 100.0 - (math.max(0, newLifeCost - newLifeUnres) * 0.5)
        end
    end

    return penalty
end

local function pick_optimal_fair_runes(b, simItem, slotName, targetSockets, lockedRunes, applicable, useFull, effBaseOut, effBaseMetrics, effBaseEnv, wsBaseOv, bossBaseDps, bossIdx, mode)
    local wDps, wEhp, wMax = mode_weights_lua(mode)
    local baseDpsVal = effective_primary_dps(effBaseMetrics, useFull)
    local blockerCtx = build_fair_blocker_context(b, simItem, slotName, effBaseOut, effBaseMetrics, effBaseEnv)

    local bossRepSlot, shouldEvalBoss, bossEvalWs = nil, false, nil
    local baseBossVal = bossBaseDps
    if bossBaseDps and bossBaseDps > 0.1 and bossIdx then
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
    local offExcl = nil
    if type(slotName) == "string" and slotName:match("^Weapon 1") then
        local unOff = check_weapon1_offhand_compat(b, simItem, slotName, nil)
        if unOff then offExcl = slotName:gsub("^Weapon 1", "Weapon 2") end
    end
    local usedLimitCounts = collect_equipped_augment_limits(b, slotName, offExcl)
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

    -- Mirror twin weapon slot under useFull + mirroredSwapSlots so FullDPS rune scoring matches evaluate_item_in_slot!
    local tmpSwapSlot, prevSwapId, tmpOffSlot, prevOffId, tmpItemId = nil, nil, nil, nil, nil
    local okRun, errRun = pcall(function()
        if useFull and ARC_BRIDGE.state.mirroredSwapSlots == true
            and (slotName == "Weapon 1" or slotName == "Weapon 2" or slotName == "Weapon 1 Swap" or slotName == "Weapon 2 Swap")
        then
            local twinName
            if slotName == "Weapon 1" then twinName = "Weapon 1 Swap"
            elseif slotName == "Weapon 2" then twinName = "Weapon 2 Swap"
            elseif slotName == "Weapon 1 Swap" then twinName = "Weapon 1"
            elseif slotName == "Weapon 2 Swap" then twinName = "Weapon 2" end
            local slotObj = b.itemsTab.slots[slotName]
            local twinSlot = twinName and b.itemsTab.slots[twinName]
            if slotObj and twinSlot and slotObj.selItemId == twinSlot.selItemId then
                prevSwapId = twinSlot.selItemId
                tmpSwapSlot = twinSlot
                tmpItemId = -999998
                b.itemsTab.items[tmpItemId] = simItem
                twinSlot.selItemId = tmpItemId
                if twinName:match("^Weapon 1") then
                    local twinOffUnequips = check_weapon1_offhand_compat(b, simItem, twinName, nil)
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

            -- Stage 2: Boss-DPS-aware tie-break on top <= 5 finalists ONLY (never mix Stage-2 with unevaluated Stage-1!)
            if shouldEvalBoss and bossRepSlot and baseBossVal and baseBossVal > 0.1 and #scored > 1 then
                local topN = math.min(#scored, 5)
                local finalists = {}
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
                    finalists[k] = entry
                end
                table.sort(finalists, function(a, b2) return a.score > b2.score end)
                for k = 1, topN do
                    scored[k] = finalists[k]
                end
            end

            local best = scored[1]
            if best then
                curRunes[idx] = best.rune.name
                usedLimitCounts[best.rune.limitKey] = (usedLimitCounts[best.rune.limitKey] or 0) + 1
                addedRunes[#addedRunes + 1] = best.rune.name
                if (best.rune.levelReq or 0) > maxAddedRuneLvl then
                    maxAddedRuneLvl = best.rune.levelReq
                end
                local secondBlockerPen = scored[2] and scored[2].blockerPen or -1e9
                if fillStep == 1 and #scored > 6 and #applicable > 24 and not (best.blockerPen > secondBlockerPen) then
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
    end)

    if tmpSwapSlot then tmpSwapSlot.selItemId = prevSwapId end
    if tmpOffSlot then tmpOffSlot.selItemId = prevOffId end
    if tmpItemId then b.itemsTab.items[tmpItemId] = nil end
    if not okRun then error(errRun) end

    simItem.runes = curRunes
    simItem:UpdateRunes()
    return curRunes, addedRunes, maxAddedRuneLvl
end

local function multiset_diff_if_superset(superList, subList)
    local counts = {}
    for _, v in ipairs(superList) do
        if type(v) == "string" and v ~= "" and v ~= "None" then
            counts[v] = (counts[v] or 0) + 1
        end
    end
    for _, v in ipairs(subList) do
        local cur = counts[v]
        if not cur or cur <= 0 then
            return false, nil
        end
        counts[v] = cur - 1
    end
    local remSub = {}
    for _, v in ipairs(subList) do remSub[v] = (remSub[v] or 0) + 1 end
    local diff = {}
    for _, v in ipairs(superList) do
        if type(v) == "string" and v ~= "" and v ~= "None" then
            if remSub[v] and remSub[v] > 0 then
                remSub[v] = remSub[v] - 1
            else
                diff[#diff + 1] = v
            end
        end
    end
    return true, diff
end

local function is_resocket_accepted(baseEv, newEv)
    local regressedBlock = ((baseEv.verdict ~= "BLOCKED") and (newEv.verdict == "BLOCKED"))
        or ((baseEv.breaksResistCap ~= true) and (newEv.breaksResistCap == true))
    if regressedBlock then
        return false
    end
    local clearedBlk = ((baseEv.verdict == "BLOCKED") and (newEv.verdict ~= "BLOCKED"))
        or ((baseEv.breaksResistCap == true) and (newEv.breaksResistCap ~= true))
    if clearedBlk then
        return true
    end
    local baseScore = baseEv.compositeScore or -1e9
    local newScore = newEv.compositeScore or -1e9
    if newScore < baseScore then
        return false
    end
    local beatScore = newScore > (baseScore + 1.0)
    local beatDps = (newEv.clearDpsPct or 0) > ((baseEv.clearDpsPct or 0) + 1.0)
    local beatEhp = (newEv.ehpPct or 0) > ((baseEv.ehpPct or 0) + 1.0)
    return beatScore or beatDps or beatEhp
end

local function simulate_fair_sockets(b, rawText, candItem, slotName, useFull, baseMetrics, bossBaseMetrics, bossIdx, mode, unparsedCnt, rawEval, autoMaxQuality, allowSockets)
    -- Gate #3 M3: Mirrored items can NEVER be socketed, Artificer'd, Anointed, Catalyzed, or Quality-upgraded!
    if candItem.mirrored then return nil end

    local simSocketsAllowed = (allowSockets ~= false)
    local slotObj = b.itemsTab.slots[slotName]
    local eqItem = slotObj and slotObj.selItemId and b.itemsTab.items[slotObj.selItemId]
    local eqSockets = eqItem and safe_u32(eqItem.itemSocketCount) or 0
    local eqQuality = eqItem and safe_u32(eqItem.quality) or 0
    local isModifiable = (not candItem.corrupted and not candItem.sanctified)

    -- 1. Amulet Anoint parity: copy equipped Allocates <Notable> onto unanointed non-corrupted candidate Amulet!
    local copiedAnoint, anointLine = nil, nil
    if simSocketsAllowed and isModifiable and eqItem and (candItem.type == "Amulet" or slotName == "Amulet") then
        if not extract_item_anoint(candItem) then
            local eqA, eqALine = extract_item_anoint(eqItem)
            if eqA then
                copiedAnoint = eqA
                anointLine = eqALine
            end
        end
    end

    -- 2. Jewellery Catalyst parity: Ring / Amulet / canHaveCatalyst ONLY (NO Belts!), Breach Ring up to 50%!
    local copiedCatalystId, copiedCatalyst, targetCatQuality = nil, nil, 0
    local canCatalyst = (candItem.type == "Ring" or candItem.type == "Amulet" or candItem.canHaveCatalyst == true)
    if simSocketsAllowed and isModifiable and canCatalyst and eqItem then
        local candCatId, _, candCatQ = extract_item_catalyst(candItem)
        if not candCatId or candCatQ <= 0 then
            local eqCatId, eqCatDesc, eqCatQ = extract_item_catalyst(eqItem)
            if eqCatId and eqCatDesc and eqCatQ > 0 then
                local maxCatQ = (candItem.baseName and candItem.baseName:find("Breach Ring", 1, true)) and 50 or 20
                copiedCatalystId = eqCatId
                copiedCatalyst = eqCatDesc
                targetCatQuality = math.min(maxCatQ, eqCatQ)
            end
        end
    end

    -- 3. Quality parity: Martial Weapons, Armour, or items with explicit "per N% Quality" scaling mods
    -- (PoE 2 1.0 caster-weapon guard: Wand/Sceptre/Spell Staff have base.weapon == nil and base.armour == nil!)
    local candQuality = safe_u32(candItem.quality)
    local hasPerQualityMod = false
    for _, list in ipairs({ candItem.enchantModLines, candItem.implicitModLines, candItem.explicitModLines }) do
        if type(list) == "table" then
            for _, m in ipairs(list) do
                if type(m) == "table" and type(m.line) == "string" and m.line:lower():match("per%s+%d+%%%s+quality") then
                    hasPerQualityMod = true
                    break
                end
            end
        end
        if hasPerQualityMod then break end
    end
    local isQualifiable = (candItem.base and (candItem.base.weapon ~= nil or candItem.base.armour ~= nil)) or hasPerQualityMod
    local targetQuality = candQuality
    if isQualifiable and isModifiable then
        if autoMaxQuality == true then
            if candQuality < 20 then
                targetQuality = 20
            end
        elseif eqQuality > candQuality then
            targetQuality = math.min(20, eqQuality)
        end
    end
    local addedQuality = math.max(0, targetQuality - candQuality)

    -- 4. Socket parity & Replaceable non-socket-bound pre-socketed runes (apples-to-apples tier cap)!
    local maxNat = max_natural_sockets(b, candItem)
    local unequippedW2 = nil
    if maxNat == 2 and type(slotName) == "string" and slotName:match("^Weapon 1") then
        local unOff, w2Item = check_weapon1_offhand_compat(b, candItem, slotName, nil)
        if unOff and w2Item then
            unequippedW2 = w2Item
            eqSockets = math.min(maxNat, eqSockets + safe_u32(w2Item.itemSocketCount))
        end
    end

    local charLvl = safe_u32(b.characterLevel or 1)
    local eqUsesSoulCore = item_uses_soul_core(b, eqItem) or (unequippedW2 ~= nil and item_uses_soul_core(b, unequippedW2))
    local runeTbl = b.data and b.data.itemMods and b.data.itemMods.Runes or {}
    local eqRuneSet = {}
    local eqHasAnyRune = false
    local eqUsesGreaterOrIdol = false
    local eqMaxRuneLvl = 0
    local function scan_eq_runes(srcIt)
        if not srcIt or type(srcIt.runes) ~= "table" then return end
        for _, rn in ipairs(srcIt.runes) do
            if type(rn) == "string" and rn ~= "" and rn ~= "None" then
                eqHasAnyRune = true
                if rn:match("^Greater ") then eqUsesGreaterOrIdol = true end
                if not is_rune_socket_bound(b, candItem, rn) then
                    eqRuneSet[rn] = true
                end
                local rd = runeTbl[rn]
                if type(rd) == "table" then
                    for _, sm in pairs(rd) do
                        if type(sm) == "table" then
                            if sm.type == "Idol" then eqUsesGreaterOrIdol = true end
                            local rL = effective_rune_level_req(rn, sm.levelReq, sm.type, opt_num(sm.limit) or 0)
                            if rL > eqMaxRuneLvl then eqMaxRuneLvl = rL end
                        end
                    end
                else
                    local rL = effective_rune_level_req(rn, 0)
                    if rL > eqMaxRuneLvl then eqMaxRuneLvl = rL end
                end
            end
        end
    end
    scan_eq_runes(eqItem)
    if unequippedW2 then scan_eq_runes(unequippedW2) end

    -- Match equipped rune tier (Greater = Lv 30, Perfect = Lv 50), flooring at 30 whenever eqItem uses Greater/SoulCore/Idol
    local fairMaxRuneLvl = eqHasAnyRune and eqMaxRuneLvl or math.min(charLvl, 30)
    if eqUsesSoulCore or eqUsesGreaterOrIdol then
        fairMaxRuneLvl = math.max(fairMaxRuneLvl, math.min(charLvl, 30))
    end

    local function is_superior_candidate_rune(rn)
        local rd = runeTbl[rn]
        if type(rd) ~= "table" then return false end
        for _, sm in pairs(rd) do
            if type(sm) == "table" then
                local lim = opt_num(sm.limit) or 0
                local rL = effective_rune_level_req(rn, sm.levelReq, sm.type, lim)
                if lim > 0 or rL > fairMaxRuneLvl or (sm.type == "SoulCore" and not eqUsesSoulCore) then
                    return true
                end
            end
        end
        return false
    end

    local candSockets = safe_u32(candItem.itemSocketCount)
    local candRunes, lockedRunes = {}, {}
    local replaceableCount = 0
    for i = 1, candSockets do
        local rn = candItem.runes and candItem.runes[i]
        if type(rn) == "string" and rn ~= "" and rn ~= "None" then
            candRunes[#candRunes + 1] = rn
            -- Never strip socket-bound runes OR superior pre-socketed runes (Perfect / limit=1 / Soul Core)!
            if (not isModifiable) or is_rune_socket_bound(b, candItem, rn) or is_superior_candidate_rune(rn) then
                lockedRunes[#lockedRunes + 1] = rn
            else
                replaceableCount = replaceableCount + 1
            end
        end
    end
    local candFilled = #candRunes
    local hasUninferredRuneLines = (candFilled == 0 and #(candItem.runeModLines or {}) > 0)
    local hadAnyCandRunes = (#candRunes > 0 or hasUninferredRuneLines)

    local targetSockets = candSockets
    if maxNat > 0 and isModifiable then
        if eqSockets > 0 then
            targetSockets = math.max(candSockets, math.min(maxNat, eqSockets))
        else
            targetSockets = candSockets
        end
    end
    local canReplacePreSocketed = simSocketsAllowed and isModifiable and (replaceableCount > 0 or hasUninferredRuneLines)
    local canSimSockets
    if not simSocketsAllowed then
        canSimSockets = false
    elseif isModifiable then
        canSimSockets = (maxNat > 0 or targetSockets > 0) and (targetSockets > #lockedRunes) and ((targetSockets > candFilled) or canReplacePreSocketed)
    else
        -- Corrupted/Sanctified: only fill already-empty sockets, never wipe uninferred rune lines!
        canSimSockets = (maxNat > 0 or targetSockets > 0) and (targetSockets > candFilled) and (not hasUninferredRuneLines)
    end

    -- Compute applicable runes BEFORE cloning / stripping pre-socketed runes so empty pool never wipes runes!
    local applicable = {}
    if canSimSockets then
        local fairOpts = {
            equippedRuneSet = eqRuneSet,
            maxRuneLevelReq = fairMaxRuneLvl,
            allowSoulCores = eqUsesSoulCore,
        }
        applicable = list_applicable_runes(b, candItem, charLvl, true, eqUsesSoulCore, fairOpts)
        if #applicable == 0 then
            canSimSockets = false
        end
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
        -- Restore naturalLevel before stripping runes + BuildAndParseRaw so old rune levelReq doesn't stick!
        if simItem.requirements and simItem.requirements.naturalLevel then
            simItem.requirements.level = simItem.requirements.naturalLevel
        end
        -- Strip non-socket-bound replaceable runes / uninferred {rune} lines cleanly before testing optimal runes!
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

    if canSimSockets then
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
                effBaseMetrics = extract_output_metrics(bOutWs, bEnvWs or ARC_BRIDGE.state.mainEnv)
            end
        end

        curRunes, addedRunes = pick_optimal_fair_runes(
            b, simItem, slotName, targetSockets, lockedRunes, applicable, useFull,
            effBaseOut, effBaseMetrics, effBaseEnv, wsBaseOv, bossBaseMetrics, bossIdx, mode
        )
    end

    local runesUnchanged = (finalSockets == candSockets and candFilled == candSockets and not hasUninferredRuneLines and runes_multiset_equal(curRunes, candRunes))
    local didReplacePreSocketed = (canSimSockets and canReplacePreSocketed and #addedRunes > 0 and not runesUnchanged)
    if canSimSockets and #candRunes > 0 and not hasUninferredRuneLines then
        local isSup, onlyNew = multiset_diff_if_superset(curRunes, candRunes)
        if isSup then
            didReplacePreSocketed = false
            addedRunes = onlyNew
        end
    end
    if runesUnchanged then
        addedRunes = {}
    end

    local onlyReplacedSameSocketCount = (not copiedAnoint and not copiedCatalyst and addedQuality <= 0
        and canSimSockets and canReplacePreSocketed and finalSockets == candSockets and (candFilled == candSockets or hasUninferredRuneLines))
    if #addedRunes == 0 and addedQuality <= 0 and not copiedAnoint and not copiedCatalyst then
        return nil
    end
    if onlyReplacedSameSocketCount and runesUnchanged then
        return nil
    end

    simItem:BuildModList()
    -- Compute maxAllRuneLvl across ALL final curRunes (both lockedRunes and addedRunes)
    local maxAllRuneLvl = 0
    for _, rn in ipairs(curRunes) do
        if type(rn) == "string" and rn ~= "" and rn ~= "None" then
            local rd = runeTbl[rn]
            local rnLvl = 0
            if type(rd) == "table" then
                for _, sm in pairs(rd) do
                    if type(sm) == "table" then
                        local rL = effective_rune_level_req(rn, sm.levelReq, sm.type, opt_num(sm.limit) or 0)
                        if rL > rnLvl then rnLvl = rL end
                    end
                end
            else
                rnLvl = effective_rune_level_req(rn, 0)
            end
            if rnLvl > maxAllRuneLvl then maxAllRuneLvl = rnLvl end
        end
    end
    if maxAllRuneLvl > 0 then
        simItem.requirements = simItem.requirements or {}
        simItem.requirements.level = math.max(safe_u32(simItem.requirements.level), maxAllRuneLvl)
    end

    local delta = evaluate_item_in_slot(b, simItem, slotName, useFull, baseMetrics, bossBaseMetrics, bossIdx, unparsedCnt)
    if didReplacePreSocketed and not onlyReplacedSameSocketCount and hadAnyCandRunes then
        -- Guarantee re-socketing existing runes (including uninferred or Artificer'd sockets) NEVER regresses!
        local keepCloneOk, keepItem = pcall(function() return new("Item"):Item(rawText) end)
        if keepCloneOk and keepItem and keepItem.base then
            local kNeeds = false
            if addedQuality > 0 then keepItem.quality = targetQuality end
            if copiedAnoint and anointLine then
                keepItem.enchantModLines = keepItem.enchantModLines or {}
                keepItem.enchantModLines[#keepItem.enchantModLines + 1] = { line = anointLine, enchant = true }
                kNeeds = true
            end
            if copiedCatalystId and targetCatQuality > 0 then
                populate_missing_mod_tags_for_catalyst(b, keepItem)
                keepItem.catalyst = copiedCatalystId
                keepItem.catalystQuality = targetCatQuality
                kNeeds = true
            end
            if kNeeds then
                pcall(function() keepItem:BuildAndParseRaw() end)
                if addedQuality > 0 then keepItem.quality = targetQuality end
            end
            keepItem:BuildModList()
            local okK, keepDelta = pcall(evaluate_item_in_slot, b, keepItem, slotName, useFull, baseMetrics, bossBaseMetrics, bossIdx, unparsedCnt)
            if okK and keepDelta then
                if not is_resocket_accepted(keepDelta, delta) then
                    delta = keepDelta
                    addedRunes = {}
                    finalSockets = candSockets
                    didReplacePreSocketed = false
                    if addedQuality <= 0 and not copiedAnoint and not copiedCatalyst then
                        return nil
                    end
                end
            end
        end
    end
    if onlyReplacedSameSocketCount and rawEval then
        if not is_resocket_accepted(rawEval, delta) then
            return nil
        end
    end

    -- Suppress no-op quality/catalyst-only fairCompare when zero stats actually changed vs rawEval!
    local isQualityOrCatalystOnly = (#addedRunes == 0 and not didReplacePreSocketed and not copiedAnoint
        and (addedQuality > 0 or copiedCatalyst ~= nil))
    if isQualityOrCatalystOnly and rawEval then
        local noEffect = (delta.verdict == rawEval.verdict)
            and (delta.breaksResistCap == rawEval.breaksResistCap)
            and (math.abs(safe_num(delta.clearDpsPct, 0) - safe_num(rawEval.clearDpsPct, 0)) < 0.05)
            and (math.abs(safe_num(delta.clearDpsDelta, 0) - safe_num(rawEval.clearDpsDelta, 0)) < 0.1)
            and (math.abs(safe_num(delta.bossDpsPct, 0) - safe_num(rawEval.bossDpsPct, 0)) < 0.05)
            and (math.abs(safe_num(delta.bossDpsDelta, 0) - safe_num(rawEval.bossDpsDelta, 0)) < 0.1)
            and (math.abs(safe_num(delta.ehpPct, 0) - safe_num(rawEval.ehpPct, 0)) < 0.05)
            and (math.abs(safe_num(delta.ehpDelta, 0) - safe_num(rawEval.ehpDelta, 0)) < 0.1)
            and (math.abs(safe_num(delta.worstMaxHitPct, 0) - safe_num(rawEval.worstMaxHitPct, 0)) < 0.05)
            and (math.abs(safe_num(delta.worstMaxHitDelta, 0) - safe_num(rawEval.worstMaxHitDelta, 0)) < 0.1)
            and (safe_num(delta.lifeDelta, 0) == safe_num(rawEval.lifeDelta, 0))
            and (safe_num(delta.esDelta, 0) == safe_num(rawEval.esDelta, 0))
            and (safe_num(delta.manaDelta, 0) == safe_num(rawEval.manaDelta, 0))
            and (safe_num(delta.spiritDelta, 0) == safe_num(rawEval.spiritDelta, 0))
            and (safe_num(delta.armourDelta, 0) == safe_num(rawEval.armourDelta, 0))
            and (safe_num(delta.evasionDelta, 0) == safe_num(rawEval.evasionDelta, 0))
            and (safe_num(delta.fireResDelta, 0) == safe_num(rawEval.fireResDelta, 0))
            and (safe_num(delta.coldResDelta, 0) == safe_num(rawEval.coldResDelta, 0))
            and (safe_num(delta.lightResDelta, 0) == safe_num(rawEval.lightResDelta, 0))
            and (safe_num(delta.chaosResDelta, 0) == safe_num(rawEval.chaosResDelta, 0))
        if noEffect then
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
        replacedPreSocketed = didReplacePreSocketed,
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
        lifeRegenNetDelta = 0,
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
                local st = t:match("^Str[a-z]*:%s*(%d+)")
                local dx = t:match("^Dex[a-z]*:%s*(%d+)")
                local it = t:match("^Int[a-z]*:%s*(%d+)")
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
                if not reqLvl and #reqParts > 0 then
                    out[#out + 1] = "Requires: Level 0, " .. table.concat(reqParts, ", ")
                else
                    local joined = {}
                    if reqLvl then joined[#joined + 1] = "Level " .. reqLvl end
                    for _, p in ipairs(reqParts) do joined[#joined + 1] = p end
                    out[#out + 1] = "Requires: " .. table.concat(joined, ", ")
                end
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

local function is_same_equipped_item(item, parsedInfo, curItem)
    if not item or not curItem then return false end
    if type(item.raw) == "string" and type(curItem.raw) == "string" then
        local r1 = item.raw:gsub("%s+", "")
        local r2 = curItem.raw:gsub("%s+", "")
        if r1 ~= "" and r1 == r2 then
            return true
        end
    end
    local t1 = (item.title or item.name or ""):lower()
    local t2 = (curItem.title or curItem.name or ""):lower()
    local b1 = (item.baseName or ""):lower()
    local b2 = (curItem.baseName or ""):lower()
    if t1 == t2 and b1 == b2
        and safe_u32(item.itemLevel) == safe_u32(curItem.itemLevel)
        and safe_u32(item.quality) == safe_u32(curItem.quality)
        and safe_u32(item.itemSocketCount) == safe_u32(curItem.itemSocketCount)
        and safe_u32(item.jewelSocketCount) == safe_u32(curItem.jewelSocketCount)
        and (item.corrupted == true) == (curItem.corrupted == true)
        and (item.sanctified == true) == (curItem.sanctified == true)
        and (item.doubleCorrupted == true) == (curItem.doubleCorrupted == true)
        and (item.mirrored == true) == (curItem.mirrored == true)
        and tostring(item.catalyst or "") == tostring(curItem.catalyst or "")
        and safe_u32(item.catalystQuality) == safe_u32(curItem.catalystQuality)
        and safe_i64(item.spiritValue or 0) == safe_i64(curItem.spiritValue or 0)
        and safe_u32(item.charmLimit or 0) == safe_u32(curItem.charmLimit or 0)
    then
        local curParsed = extract_parsed_item_info(curItem)
        local ml1 = parsedInfo and parsedInfo.modLines or {}
        local ml2 = curParsed and curParsed.modLines or {}
        if #ml1 == #ml2 then
            local allMatch = true
            for k = 1, #ml1 do
                local l1 = (ml1[k].line or ""):gsub("%s+", " "):match("^%s*(.-)%s*$")
                local l2 = (ml2[k].line or ""):gsub("%s+", " "):match("^%s*(.-)%s*$")
                if l1 ~= l2 then
                    allMatch = false
                    break
                end
            end
            if allMatch then
                return true
            end
        end
    end
    return false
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

    local alreadyEquippedSlot = nil
    for _, slotName in ipairs(candidateSlots) do
        local slotObj = b.itemsTab.slots[slotName]
        local curItem = slotObj and slotObj.selItemId and b.itemsTab.items[slotObj.selItemId]
        if curItem and is_same_equipped_item(item, parsedInfo, curItem) then
            alreadyEquippedSlot = slotName
            break
        end
    end

    local useFull = has_multi_full_dps(b)
    local baseMetrics = extract_output_metrics(ARC_BRIDGE.state.calcBase)
    local bossBaseDps = (ARC_BRIDGE.state.bossBaseEval and safe_num(ARC_BRIDGE.state.bossBaseEval.dps, 0) > 0.1)
        and ARC_BRIDGE.state.bossBaseEval.dps or nil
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

    if alreadyEquippedSlot and not reqSlot then
        for _, ev in ipairs(evaluations) do
            if ev.slotName == alreadyEquippedSlot then
                bestEval = ev
                break
            end
        end
    end

    local fairCompare = nil
    local fairCompareBySlot = nil
    if req.simulateFairSockets == true and bestEval then
        local rankedEvals = {}
        for _, ev in ipairs(evaluations) do rankedEvals[#rankedEvals + 1] = ev end
        table.sort(rankedEvals, is_better_slot_eval)
        local fairTargets = {}
        local seenFairTarget = {}
        if alreadyEquippedSlot and not reqSlot and bestEval.slotName == alreadyEquippedSlot then
            fairTargets[#fairTargets + 1] = bestEval
            seenFairTarget[bestEval.slotName] = true
        end
        for _, ev in ipairs(rankedEvals) do
            if #fairTargets >= 2 then break end
            if not seenFairTarget[ev.slotName] then
                fairTargets[#fairTargets + 1] = ev
                seenFairTarget[ev.slotName] = true
            end
        end
        for _, ev in ipairs(fairTargets) do
            local okF, fc = pcall(
                simulate_fair_sockets, b, rawText, item, ev.slotName, useFull,
                baseMetrics, bossBaseDps, bossIdx, nil, parsedInfo.unparsedModCount, ev
            )
            if okF and fc then
                fairCompareBySlot = fairCompareBySlot or {}
                fairCompareBySlot[ev.slotName] = fc
            end
        end
        if fairCompareBySlot then
            if not (alreadyEquippedSlot and not reqSlot) then
                local bestEffective = (fairCompareBySlot[bestEval.slotName] and fairCompareBySlot[bestEval.slotName].delta) or bestEval
                for _, ev in ipairs(evaluations) do
                    if ev.slotName ~= bestEval.slotName then
                        local candEffective = (fairCompareBySlot[ev.slotName] and fairCompareBySlot[ev.slotName].delta) or ev
                        if is_better_slot_eval(candEffective, bestEffective) then
                            bestEval = ev
                            bestEffective = candEffective
                        end
                    end
                end
            end
            fairCompare = fairCompareBySlot[bestEval.slotName]
        end
    end

    ARC_BRIDGE.state.totalCalcs = ARC_BRIDGE.state.totalCalcs + 1
    if ARC_BRIDGE.state.totalCalcs % 20 == 0 then
        collectgarbage("step", 200)
    end

    return {
        parsedItem = parsedInfo,
        alreadyEquippedSlot = alreadyEquippedSlot,
        bestSlot = bestEval and bestEval.slotName or candidateSlots[1],
        best = bestEval,
        fairCompare = fairCompare,
        fairCompareBySlot = fairCompareBySlot,
        allSlots = evaluations,
        baseMetrics = baseMetrics,
        calcMs = safe_u32(GetTime() - t0),
    }
end

local function compute_mode_gain_pct(delta, mode, baseMetrics)
    if not delta then return -100.0 end
    local dpsPct = safe_num(delta.clearDpsPct, 0)
    local bossPct = delta.bossDpsPct ~= nil and safe_num(delta.bossDpsPct, dpsPct) or nil
    local effDps = bossPct and ((dpsPct * 0.65) + (bossPct * 0.35)) or dpsPct
    local ehpPctRaw = safe_num(delta.ehpPct, 0)
    local worstPct = safe_num(delta.worstMaxHitPct, 0)
    local m = (opt_str(mode) or "balanced"):lower()
    local refM = baseMetrics or (ARC_BRIDGE.state.calcBase and extract_output_metrics(ARC_BRIDGE.state.calcBase)) or nil
    local afterM = delta.afterMetrics
    -- Damp PoE 2's 0-Evasion -> ~14% Evade EHP mirage on pure-ES / pure-Armour builds when Max Hit does not grow
    local ehpPct = ehpPctRaw
    if refM and afterM and ehpPctRaw > 2.0 and worstPct <= 0.35 then
        local refEv = safe_num(refM.evasion, 0)
        if refEv < 600 and (safe_num(refM.energyShield, 0) >= 1200 or safe_num(refM.armour, 0) >= 1200) then
            local dEv = safe_num(afterM.evasion, 0) - refEv
            if dEv > 15 and safe_num(delta.esDelta, 0) <= 20 and safe_num(delta.lifeDelta, 0) <= 15 then
                ehpPct = ehpPctRaw * 0.20
            end
        end
    end
    local goalBonus = (refM and afterM) and compute_goal_mode_bonus(m, refM, refM, afterM, delta.slotName, false) or 0.0
    local gain
    if m == "dps" or m == "max_dps" then
        gain = effDps
    elseif m == "survival" or m == "ehp" then
        gain = (ehpPct * 0.60) + (worstPct * 0.40)
    elseif m == "max_ehp" then
        gain = (effDps * 0.10) + (ehpPct * 0.55) + (worstPct * 0.45) + (goalBonus * 0.5)
    elseif m == "cap_resists" then
        gain = (effDps * 0.25) + (ehpPct * 0.35) + (worstPct * 0.25) + goalBonus
    elseif m == "fix_spirit" then
        gain = (effDps * 0.35) + (ehpPct * 0.25) + (worstPct * 0.15) + goalBonus
    elseif m == "fix_sustain" then
        gain = (effDps * 0.30) + (ehpPct * 0.30) + (worstPct * 0.15) + goalBonus
    elseif m == "auto_fix" then
        gain = (effDps * 0.60) + (ehpPct * 0.25) + (worstPct * 0.15) + goalBonus
    else
        -- Convex balanced blend (weights sum to 1.00; zero ilvl bias)
        gain = (effDps * 0.60) + (ehpPct * 0.25) + (worstPct * 0.15)
    end
    local hasNonLevelBlockerWarn = false
    if type(delta.warnings) == "table" then
        for _, w in ipairs(delta.warnings) do
            if type(w) == "string"
                and (w:find("Limited to", 1, true)
                    or w:find("Augment limit", 1, true)
                    or w:find("cannot survive", 1, true))
            then
                hasNonLevelBlockerWarn = true
                break
            end
        end
    end
    local isOnlyLevelBlocked = (delta.verdict == "BLOCKED")
        and (delta.hasLevelBlocker == true)
        and (delta.hasAttrBlocker ~= true)
        and (delta.hasSpiritBlocker ~= true)
        and (delta.hasManaBlocker ~= true)
        and (delta.disablesMainSkill ~= true)
        and (not hasNonLevelBlockerWarn)
    if delta.verdict == "BLOCKED" and not isOnlyLevelBlocked then
        gain = gain - 100.0
    else
        if delta.breaksResistCap == true then
            gain = gain - 15.0
        end
        if worstPct <= -12.0 then
            gain = gain - math.min(25.0, math.abs(worstPct) * 0.5)
        end
        if delta.slotName == "Boots" and safe_num(delta.moveSpeedDeltaPct, 0) <= -10.0 then
            gain = math.min(0.0, gain - math.abs(safe_num(delta.moveSpeedDeltaPct, 0)) * 0.4)
        end
    end
    return round_n(gain, 2)
end

local function is_better_batch_eval(candEv, candGain, bestEv, bestGain)
    if not bestEv then return true end
    local cBlocked = (candEv.verdict == "BLOCKED")
    local bBlocked = (bestEv.verdict == "BLOCKED")
    if cBlocked ~= bBlocked then return not cBlocked end
    local cRes = (candEv.breaksResistCap == true)
    local bRes = (bestEv.breaksResistCap == true)
    if cRes ~= bRes then return not cRes end
    return candGain > bestGain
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
    local autoMaxQuality
    if req.autoMaxQuality ~= nil then
        autoMaxQuality = (req.autoMaxQuality == true)
    else
        autoMaxQuality = simFair
    end
    local itemsIn = type(req.items) == "table" and req.items or {}

    local useFull = has_multi_full_dps(b)
    local baseMetrics = extract_output_metrics(ARC_BRIDGE.state.calcBase)
    local bossBaseDps = (ARC_BRIDGE.state.bossBaseEval and safe_num(ARC_BRIDGE.state.bossBaseEval.dps, 0) > 0.1)
        and ARC_BRIDGE.state.bossBaseEval.dps or nil
    local bossIdx = ARC_BRIDGE.state.bossSkillIndex

    local out = {}
    local evaluated = 0
    local maxN = math.min(#itemsIn, 10)

    for i = 1, maxN do
        local entry = itemsIn[i]
        local cid = opt_str(entry and entry.id) or tostring(i)
        local rawText = normalize_requirements_block(opt_str(entry and entry.rawText) or "")
        if rawText == "" then
            out[#out + 1] = { id = cid, ok = false, slotName = reqSlot or "", modeGainPct = 0, error = "Empty item text" }
        elseif has_unidentified_line(rawText) then
            out[#out + 1] = { id = cid, ok = false, slotName = reqSlot or "", modeGainPct = 0, error = "Item is Unidentified" }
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
                    local slotEvals = {}
                    for _, sName in ipairs(candSlots) do
                        local dupSlot = check_item_limit_blocker(b, item, sName)
                        if not dupSlot then
                            local okEv, ev = pcall(
                                evaluate_item_in_slot, b, item, sName, useFull,
                                baseMetrics, bossBaseDps, bossIdx, parsedInfo.unparsedModCount
                            )
                            if okEv and ev then
                                local g = compute_mode_gain_pct(ev, mode, baseMetrics)
                                slotEvals[#slotEvals + 1] = { ev = ev, gain = g }
                            end
                        end
                    end
                    table.sort(slotEvals, function(a, c)
                        return is_better_batch_eval(a.ev, a.gain, c.ev, c.gain)
                    end)

                    local bestEntry = slotEvals[1]
                    if not bestEntry then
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
                        local bestSlotName = bestEntry.ev.slotName
                        local fairCompare = nil
                        local finalDelta = bestEntry.ev
                        local finalGain = bestEntry.gain
                        if simFair or autoMaxQuality then
                            local maxFairSlots = math.min(#slotEvals, 2)
                            for k = 1, maxFairSlots do
                                local se = slotEvals[k]
                                local okF, fc = pcall(
                                    simulate_fair_sockets, b, rawText, item, se.ev.slotName, useFull,
                                    baseMetrics, bossBaseDps, bossIdx, mode, parsedInfo.unparsedModCount, se.ev,
                                    autoMaxQuality, simFair
                                )
                                if okF and fc and fc.delta then
                                    local fg = compute_mode_gain_pct(fc.delta, mode, baseMetrics)
                                    local regressed = ((se.ev.verdict ~= "BLOCKED") and (fc.delta.verdict == "BLOCKED"))
                                        or ((se.ev.breaksResistCap ~= true) and (fc.delta.breaksResistCap == true))
                                    local clearedBlocker = ((se.ev.verdict == "BLOCKED") and (fc.delta.verdict ~= "BLOCKED"))
                                        or ((se.ev.breaksResistCap == true) and (fc.delta.breaksResistCap ~= true))
                                    if not regressed and (clearedBlocker or fg > se.gain) then
                                        if is_better_batch_eval(fc.delta, fg, finalDelta, finalGain) then
                                            fairCompare = fc
                                            finalGain = fg
                                            finalDelta = fc.delta
                                            bestSlotName = se.ev.slotName
                                        end
                                    end
                                end
                            end
                        end
                        local am = finalDelta.afterMetrics or {}
                        out[#out + 1] = {
                            id = cid,
                            ok = true,
                            slotName = bestSlotName,
                            modeGainPct = finalGain,
                            delta = finalDelta,
                            fairCompare = fairCompare,
                            parsedItem = parsedInfo,
                            strDelta = safe_i64(finalDelta.strDelta or 0),
                            dexDelta = safe_i64(finalDelta.dexDelta or 0),
                            intDelta = safe_i64(finalDelta.intDelta or 0),
                            moveSpeedDeltaPct = round_n(finalDelta.moveSpeedDeltaPct or 0, 1),
                            manaSustainNetDelta = round_n(finalDelta.manaSustainNetDelta or 0, 1),
                            lifeRegenNetDelta = round_n(finalDelta.lifeRegenNetDelta or 0, 1),
                            postFireRes = safe_i64(am.fireRes or 0),
                            postColdRes = safe_i64(am.coldRes or 0),
                            postLightRes = safe_i64(am.lightRes or 0),
                            postChaosRes = safe_i64(am.chaosRes or 0),
                            postSpiritUnreservedStrict = safe_i64(am.spiritUnreservedStrict ~= nil and am.spiritUnreservedStrict or (am.spiritUnreserved or 0)),
                            postStr = safe_i64(am.str or 0),
                            postDex = safe_i64(am.dex or 0),
                            postInt = safe_i64(am.intel or 0),
                            postReqStr = safe_i64(am.reqStr or 0),
                            postReqDex = safe_i64(am.reqDex or 0),
                            postReqInt = safe_i64(am.reqInt or 0),
                            postLifeRegenNet = round_n(am.lifeRegenNet ~= nil and am.lifeRegenNet or (am.lifeRegen or 0), 1),
                            postManaSustainNet = round_n(am.manaSustainNet or 0, 1),
                            postMoveSpeedPct = round_n(am.moveSpeedPct or 0, 1),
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

-- =========================================================================
-- v8.8.0: VIRTUAL MULTI-SLOT SWAP CART (Simultaneous PoB2 Simulation)
-- =========================================================================

local function infer_item_runes_for_fair(b, eqItem)
    local out = {}
    if not eqItem then return out end
    if type(eqItem.runes) == "table" then
        for _, rn in ipairs(eqItem.runes) do
            if type(rn) == "string" and rn ~= "" and rn ~= "None" then
                out[#out + 1] = rn
            end
        end
    end
    if #out > 0 then return out end
    if type(eqItem.runeModLines) ~= "table" or #eqItem.runeModLines == 0 then
        return out
    end
    local runeTbl = b and b.data and b.data.itemMods and b.data.itemMods.Runes
    if type(runeTbl) ~= "table" or not eqItem.base then return out end
    local okT, bt, st = pcall(function() return eqItem:GetSocketedAugmentTypes() end)
    if not okT or (not bt and not st) then return out end
    local maxSocks = math.max(1, max_natural_sockets(b, eqItem), safe_u32(eqItem.itemSocketCount))
    for _, ml in ipairs(eqItem.runeModLines) do
        if type(ml) == "table" and type(ml.line) == "string" then
            local clean = ml.line:gsub("%b{}", ""):gsub("%s*%(rune%)%s*$", ""):gsub("%s+", " "):match("^%s*(.-)%s*$")
            local lo = clean and clean:lower() or ""
            if lo ~= "" then
                local loTpl = lo:gsub("%d+%.?%d*", "#")
                local loNum = tonumber(lo:match("(%d+%.?%d*)"))
                local bestName, bestCopies, bestPrio, bestBase = nil, 0, -1, -1
                for rName, rData in pairs(runeTbl) do
                    local sm = (st and rData[st]) or (bt and rData[bt])
                    if type(sm) == "table" and #sm == 1 and type(sm[1]) == "string" then
                        local rLo = sm[1]:gsub("%b{}", ""):gsub("%s+", " "):match("^%s*(.-)%s*$"):lower()
                        local copies, prio, bNum = 0, -1, 0
                        if rLo == lo then
                            copies = 1
                            prio = ((opt_num(sm.limit) or 0) == 0 and sm.type == "Rune") and 4 or 3
                            bNum = tonumber(rLo:match("(%d+%.?%d*)")) or 0
                        elseif loNum and loNum > 0 and rLo:gsub("%d+%.?%d*", "#") == loTpl then
                            local rNum = tonumber(rLo:match("(%d+%.?%d*)"))
                            if rNum and rNum > 0 and loNum >= rNum then
                                local ratio = loNum / rNum
                                local rInt = math.floor(ratio + 0.5)
                                if rInt >= 1 and rInt <= maxSocks and math.abs(ratio - rInt) < 0.01 then
                                    copies = rInt
                                    prio = ((opt_num(sm.limit) or 0) == 0 and sm.type == "Rune") and 2 or 1
                                    bNum = rNum
                                end
                            end
                        end
                        if copies > 0 then
                            local better = (prio > bestPrio)
                                or (prio == bestPrio and copies < bestCopies)
                                or (prio == bestPrio and copies == bestCopies and bNum > bestBase)
                                or (prio == bestPrio and copies == bestCopies and bNum == bestBase and (not bestName or rName < bestName))
                            if better then
                                bestName, bestCopies, bestPrio, bestBase = rName, copies, prio, bNum
                            end
                        end
                    end
                end
                if bestName and bestCopies > 0 then
                    for _ = 1, bestCopies do
                        if #out < maxSocks then
                            out[#out + 1] = bestName
                        end
                    end
                end
            end
        end
    end
    return out
end

local function prepare_multi_fair_item(b, rawText, baseItem, slotName, autoMaxQuality, simFair, cartReplacedSlots, cartCommittedLimits)
    if not baseItem or not baseItem.base then return baseItem, {} end
    if not autoMaxQuality and not simFair then return baseItem, {} end
    -- Mirrored items can never be socketed, quality-upgraded, anointed, or catalyzed.
    -- Corrupted/Sanctified items CANNOT modify quality/anoint/catalyst/socket-count,
    -- but CAN fill already-empty sockets (matching simulate_fair_sockets:2770, 2936-2937).
    if baseItem.mirrored == true then return baseItem, {} end
    local isModifiable = (baseItem.corrupted ~= true and baseItem.sanctified ~= true)

    local slotObj = b.itemsTab.slots[slotName]
    local eqItem = slotObj and slotObj.selItemId and b.itemsTab.items[slotObj.selItemId]
    local eqQuality = eqItem and safe_u32(eqItem.quality) or 0
    local fairNotes = {}
    local targetQuality = safe_u32(baseItem.quality)
    local addedQuality = 0

    if isModifiable then
        local hasPerQualityMod = false
        for _, list in ipairs({ baseItem.enchantModLines, baseItem.implicitModLines, baseItem.explicitModLines }) do
            if type(list) == "table" then
                for _, m in ipairs(list) do
                    if type(m) == "table" and type(m.line) == "string" and m.line:lower():match("per%s+%d+%%%s+quality") then
                        hasPerQualityMod = true
                        break
                    end
                end
            end
            if hasPerQualityMod then break end
        end
        local isQual = (baseItem.base and (baseItem.base.weapon ~= nil or baseItem.base.armour ~= nil)) or hasPerQualityMod
        if isQual then
            if autoMaxQuality == true then
                if targetQuality < 20 then
                    addedQuality = 20 - targetQuality
                    targetQuality = 20
                end
            elseif simFair == true and eqQuality > targetQuality then
                local capQ = math.min(20, eqQuality)
                addedQuality = capQ - targetQuality
                targetQuality = capQ
            end
        end
    end

    local copiedAnoint, anointLine = nil, nil
    if simFair and isModifiable and eqItem and (baseItem.type == "Amulet" or slotName == "Amulet") then
        if not extract_item_anoint(baseItem) then
            local eqA, eqALine = extract_item_anoint(eqItem)
            if eqA and eqALine then
                copiedAnoint = eqA
                anointLine = eqALine
            end
        end
    end

    local copiedCatId, copiedCatDesc, targetCatQ = nil, nil, 0
    local canCat = (baseItem.type == "Ring" or baseItem.type == "Amulet" or baseItem.canHaveCatalyst == true)
    if simFair and isModifiable and eqItem and canCat then
        local candCatId, _, candCatQ = extract_item_catalyst(baseItem)
        if not candCatId or candCatQ <= 0 then
            local eqCatId, eqCatDesc, eqCatQ = extract_item_catalyst(eqItem)
            if eqCatId and eqCatDesc and eqCatQ > 0 then
                local maxCatQ = (baseItem.baseName and baseItem.baseName:find("Breach Ring", 1, true)) and 50 or 20
                copiedCatId = eqCatId
                copiedCatDesc = eqCatDesc
                targetCatQ = math.min(maxCatQ, eqCatQ)
            end
        end
    end

    -- Fast apples-to-apples rune parity: copy legal equipped slot runes (explicit or inferred from runeModLines)
    -- into empty candidate sockets while strictly enforcing character-wide Limited-to-N augment limits!
    local copiedRunes = {}
    local targetSockets = safe_u32(baseItem.itemSocketCount)
    if simFair and eqItem then
        local eqRuneNames = infer_item_runes_for_fair(b, eqItem)
        if #eqRuneNames > 0 then
            local maxNat = max_natural_sockets(b, baseItem)
            local eqSocks = math.max(safe_u32(eqItem.itemSocketCount), #eqRuneNames)
            if isModifiable and maxNat > 0 and eqSocks > 0 then
                targetSockets = math.max(targetSockets, math.min(maxNat, eqSocks))
            end
            local filledCnt = 0
            for i = 1, targetSockets do
                local rn = baseItem.runes and baseItem.runes[i]
                if type(rn) == "string" and rn ~= "" and rn ~= "None" then
                    filledCnt = filledCnt + 1
                end
            end
            local hasUninferred = (filledCnt == 0 and #(baseItem.runeModLines or {}) > 0)
            if targetSockets > filledCnt and not hasUninferred then
                local charLvl = safe_u32(b.characterLevel or 1)
                local eqSet = {}
                for _, rn in ipairs(eqRuneNames) do
                    if type(rn) == "string" and rn ~= "" and rn ~= "None" and not is_rune_socket_bound(b, baseItem, rn) then
                        eqSet[rn] = true
                    end
                end
                local applicable = list_applicable_runes(b, baseItem, charLvl, true, true, {
                    equippedRuneSet = eqSet,
                    maxRuneLevelReq = charLvl,
                    allowSoulCores = true,
                })
                local legalByName = {}
                for _, a in ipairs(applicable) do
                    legalByName[a.name] = true
                end

                -- Count character-wide limited augments across all OTHER active slots (excluding replaced cart slots)
                -- plus all already-committed cart runes so we NEVER self-inflict a Limited-to-1 blocker!
                local usedLimits = {}
                local ws = weapon_set_of_slot_name(slotName)
                    or get_skill_group_weapon_set(b, ARC_BRIDGE.state.clearSkillIndex or b.mainSocketGroup or 1)
                local activeSlots = {
                    weapon_slot_for_set("Weapon 1", ws),
                    weapon_slot_for_set("Weapon 2", ws),
                    "Helmet", "Body Armour", "Gloves", "Boots",
                    "Amulet", "Ring 1", "Ring 2", "Ring 3", "Belt",
                }
                for _, sN in ipairs(activeSlots) do
                    local isReplaced = (sN == slotName) or (type(cartReplacedSlots) == "table" and cartReplacedSlots[sN] == true)
                    if not isReplaced then
                        local sl = b.itemsTab.slots[sN]
                        local shownOk = true
                        if sl and not sl.weaponSet and type(sl.shown) == "function" then
                            local okSh, sh = pcall(sl.shown)
                            if okSh and not sh then shownOk = false end
                        end
                        local it = sl and (not sl.inactive) and shownOk and sl.selItemId and b.itemsTab.items[sl.selItemId]
                        if it and type(it.runes) == "table" then
                            for _, rn in ipairs(it.runes) do
                                if type(rn) == "string" and rn ~= "" and rn ~= "None" then
                                    local lkey, lim = rune_limit_key(b, it, rn)
                                    if lim and lim > 0 then
                                        usedLimits[lkey] = (usedLimits[lkey] or 0) + 1
                                    end
                                end
                            end
                        end
                    end
                end
                if type(cartCommittedLimits) == "table" then
                    for lk, cnt in pairs(cartCommittedLimits) do
                        usedLimits[lk] = (usedLimits[lk] or 0) + cnt
                    end
                elseif type(baseItem.runes) == "table" then
                    for _, rn in ipairs(baseItem.runes) do
                        if type(rn) == "string" and rn ~= "" and rn ~= "None" then
                            local lkey, lim = rune_limit_key(b, baseItem, rn)
                            if lim and lim > 0 then
                                usedLimits[lkey] = (usedLimits[lkey] or 0) + 1
                            end
                        end
                    end
                end

                local need = targetSockets - filledCnt
                for _, rn in ipairs(eqRuneNames) do
                    if #copiedRunes >= need then break end
                    if type(rn) == "string" and legalByName[rn] then
                        local lkey, lim = rune_limit_key(b, baseItem, rn)
                        if not lim or lim <= 0 or (usedLimits[lkey] or 0) < lim then
                            copiedRunes[#copiedRunes + 1] = rn
                            if lim and lim > 0 then
                                usedLimits[lkey] = (usedLimits[lkey] or 0) + 1
                                if type(cartCommittedLimits) == "table" then
                                    cartCommittedLimits[lkey] = (cartCommittedLimits[lkey] or 0) + 1
                                end
                            end
                        end
                    end
                end
            end
        end
    end

    if addedQuality <= 0 and not copiedAnoint and not copiedCatId and #copiedRunes == 0 then
        return baseItem, fairNotes
    end

    local origReqLvl = safe_u32(baseItem.requirements and baseItem.requirements.level)
    local okClone, simItem = pcall(function() return new("Item"):Item(rawText) end)
    if not okClone or not simItem or not simItem.base then
        return baseItem, {}
    end
    local needsReparse = false
    if addedQuality > 0 then
        simItem.quality = targetQuality
        fairNotes[#fairNotes + 1] = "+" .. tostring(addedQuality) .. "% Quality"
    end
    if copiedAnoint and anointLine then
        simItem.enchantModLines = simItem.enchantModLines or {}
        simItem.enchantModLines[#simItem.enchantModLines + 1] = { line = anointLine, enchant = true }
        needsReparse = true
        fairNotes[#fairNotes + 1] = "Anoint: " .. copiedAnoint
    end
    if copiedCatId and targetCatQ > 0 then
        populate_missing_mod_tags_for_catalyst(b, simItem)
        simItem.catalyst = copiedCatId
        simItem.catalystQuality = targetCatQ
        needsReparse = true
        fairNotes[#fairNotes + 1] = "+" .. tostring(targetCatQ) .. "% " .. copiedCatDesc .. " Catalyst"
    end
    if needsReparse then
        local okR = pcall(function() simItem:BuildAndParseRaw() end)
        if not okR or not simItem.base then return baseItem, {} end
        if addedQuality > 0 then simItem.quality = targetQuality end
    end
    if #copiedRunes > 0 then
        simItem.itemSocketCount = targetSockets
        simItem.runes = simItem.runes or {}
        local ci = 1
        for sIdx = 1, targetSockets do
            local cur = simItem.runes[sIdx]
            if (not cur or cur == "" or cur == "None") and copiedRunes[ci] then
                simItem.runes[sIdx] = copiedRunes[ci]
                ci = ci + 1
            end
        end
        if simItem.UpdateRunes then
            pcall(function() simItem:UpdateRunes() end)
        end
        fairNotes[#fairNotes + 1] = table.concat(copiedRunes, ", ")
    end
    simItem:BuildModList()
    -- Restore/enforce level requirement across ALL final runes (matching simulate_fair_sockets:3049-3070)
    -- so pre-socketed higher-level runes NEVER lose their level blocker after UpdateRunes()!
    local runeTbl = b.data and b.data.itemMods and b.data.itemMods.Runes or {}
    local maxAllRuneLvl = origReqLvl
    for _, rn in ipairs(simItem.runes or {}) do
        if type(rn) == "string" and rn ~= "" and rn ~= "None" then
            local rd = runeTbl[rn]
            local rnLvl = 0
            if type(rd) == "table" then
                for _, sm in pairs(rd) do
                    if type(sm) == "table" then
                        local rL = effective_rune_level_req(rn, sm.levelReq, sm.type, opt_num(sm.limit) or 0)
                        if rL > rnLvl then rnLvl = rL end
                    end
                end
            else
                rnLvl = effective_rune_level_req(rn, 0)
            end
            if rnLvl > maxAllRuneLvl then maxAllRuneLvl = rnLvl end
        end
    end
    if maxAllRuneLvl > 0 then
        simItem.requirements = simItem.requirements or {}
        simItem.requirements.level = math.max(safe_u32(simItem.requirements.level), maxAllRuneLvl)
    end
    return simItem, fairNotes
end

local function resolve_multi_slot_name(b, item, rawSlot, usedSlots)
    local norm = normalize_slot_name(rawSlot)
    local isJewelReq = (norm == "Jewel") or (type(rawSlot) == "string" and rawSlot:lower():match("^jewel%s*%d*$") ~= nil)
    if isJewelReq or (not norm and item and item.type == "Jewel") then
        local allocJewels = {}
        for sName, slot in pairs(b.itemsTab.slots or {}) do
            if type(sName) == "string" and slot.nodeId and not slot.inactive
                and b.spec and b.spec.allocNodes and b.spec.allocNodes[slot.nodeId] then
                allocJewels[#allocJewels + 1] = { name = sName, nodeId = slot.nodeId }
            end
        end
        table.sort(allocJewels, function(a, c) return a.nodeId < c.nodeId end)
        if norm and b.itemsTab.slots[norm] and not b.itemsTab.slots[norm].inactive then
            return norm
        end
        local ord = type(rawSlot) == "string" and tonumber(rawSlot:match("^[Jj]ewel%s*(%d+)$")) or nil
        if ord and allocJewels[ord] then
            return allocJewels[ord].name
        end
        for _, aj in ipairs(allocJewels) do
            if not usedSlots[aj.name] then
                return aj.name
            end
        end
        if allocJewels[1] then return allocJewels[1].name end
    end
    if norm and b.itemsTab.slots[norm] then
        return norm
    end
    local cands = get_valid_candidate_slots(b, item, norm)
    for _, c in ipairs(cands) do
        if not usedSlots[c] then return c end
    end
    return cands[1] or norm
end

local function collect_multi_warnings(b, appliedList, baseOut, newOut, baseMetrics, newMetrics, swapEnv, baseDpsVal, newDpsVal, multiUnequipsOff, offMsg, baseEnvOverride, activeWs)
    local warnings = {}
    local flags = {
        hasLevelBlocker = false,
        hasAttrBlocker = false,
        hasSpiritBlocker = false,
        hasManaBlocker = false,
        hasSevereManaDrain = false,
        dropsMaxHit = false,
        breaksResistCap = false,
        unequipsOffhand = (multiUnequipsOff == true),
        disablesMainSkill = false,
        unreservedLifeZero = false,
        hasLimitBlocker = false,
        spiritGainBonus = 0,
        totemLimitBonus = 0,
        unparsedCnt = 0,
        isUniqueOrSpecial = false,
    }
    local effBaseEnv = baseEnvOverride or ARC_BRIDGE.state.mainEnv
    local charLvl = safe_u32(b.characterLevel or 1)
    local appliedBySlot = {}
    local appliedItemSet = {}
    local wsList = {}
    local wsSeen = {}
    local initWs = activeWs or get_skill_group_weapon_set(b, ARC_BRIDGE.state.clearSkillIndex or b.mainSocketGroup or 1)
    wsSeen[initWs] = true
    wsList[1] = initWs

    for _, ap in ipairs(appliedList) do
        appliedBySlot[ap.slotName] = ap.item
        appliedItemSet[ap.item] = true
        local apWs = weapon_set_of_slot_name(ap.slotName)
        if apWs and not wsSeen[apWs] then
            wsSeen[apWs] = true
            wsList[#wsList + 1] = apWs
        end
        flags.unparsedCnt = flags.unparsedCnt + safe_u32(ap.unparsedCnt or 0)
        if is_unique_or_special_item(ap.item) then
            flags.isUniqueOrSpecial = true
        end
        local reqLvl = safe_u32(ap.item.requirements and ap.item.requirements.level)
        if reqLvl > charLvl then
            flags.hasLevelBlocker = true
            warnings[#warnings + 1] = string.format("%s requires Level %d (you are Level %d)", ap.slotName, reqLvl, charLvl)
        end
        local dupSlot, dupMsg = check_item_limit_blocker(b, ap.item, ap.slotName)
        if dupSlot then
            flags.hasLimitBlocker = true
            warnings[#warnings + 1] = dupMsg or ("Limited to 1 — duplicate in " .. dupSlot)
        end
    end

    -- Character-wide rune / augment limit check per active weapon set (including Swap / Set 3 & slot.shown()!)
    do
        local augWarned = {}
        for _, wsCheck in ipairs(wsList) do
            local augCounts = {}
            local augSlots = {
                weapon_slot_for_set("Weapon 1", wsCheck),
                weapon_slot_for_set("Weapon 2", wsCheck),
                "Helmet", "Body Armour", "Gloves", "Boots",
                "Amulet", "Ring 1", "Ring 2", "Ring 3", "Belt",
            }
            for _, sName in ipairs(augSlots) do
                local sl = b.itemsTab.slots[sName]
                local shownOk = true
                if sl and not sl.weaponSet and type(sl.shown) == "function" then
                    local okSh, sh = pcall(sl.shown)
                    if okSh and not sh then shownOk = false end
                end
                local it = sl and (not sl.inactive) and shownOk and sl.selItemId and b.itemsTab.items[sl.selItemId]
                if it and type(it.runes) == "table" then
                    for _, rn in ipairs(it.runes) do
                        if type(rn) == "string" and rn ~= "" and rn ~= "None" then
                            local lkey, lim = rune_limit_key(b, it, rn)
                            if lim and lim > 0 then
                                augCounts[lkey] = (augCounts[lkey] or 0) + 1
                                if augCounts[lkey] > lim and not augWarned[lkey] then
                                    augWarned[lkey] = true
                                    flags.hasLimitBlocker = true
                                    warnings[#warnings + 1] = string.format("Augment limit exceeded: %s (Limited to %d)", rn, math.floor(lim))
                                end
                            end
                        end
                    end
                end
            end
        end
    end

    if multiUnequipsOff and offMsg then
        warnings[#warnings + 1] = offMsg
    end

    -- Attribute requirements across full post-cart requirementsTable using per-entry baseDefByEntry
    -- (matching collect_swap_warnings:1220-1334 so Gemling/Jarngreipr item blockers are NEVER silenced by Gem reqs!)
    local modDB = (swapEnv and swapEnv.player and swapEnv.player.modDB)
        or (effBaseEnv and effBaseEnv.player and effBaseEnv.player.modDB)
        or (b.calcsTab and b.calcsTab.mainEnv and b.calcsTab.mainEnv.player and b.calcsTab.mainEnv.player.modDB)
    local ignoreAttrReq = modDB and modDB:Flag(nil, "IgnoreAttributeRequirements") or false
    local gemHighestAttr = modDB and modDB:Flag(nil, "GemAttributeRequirementsSatisfiedByHighestAttribute") or false
    local strSatisfiesMelee = modDB and modDB:Flag(nil, "StrengthSatisfiesMeleeWeaponsAndSkills") or false
    if not ignoreAttrReq then
        local newHaveMap = { Str = newMetrics.str or 0, Dex = newMetrics.dex or 0, Int = newMetrics.intel or 0 }
        local baseHaveMap = { Str = baseMetrics.str or 0, Dex = baseMetrics.dex or 0, Int = baseMetrics.intel or 0 }
        local baseReqFallback = { Str = baseMetrics.reqStr or 0, Dex = baseMetrics.reqDex or 0, Int = baseMetrics.reqInt or 0 }
        local highNew = math.max(newHaveMap.Str, newHaveMap.Dex, newHaveMap.Int)
        local highBase = math.max(baseHaveMap.Str, baseHaveMap.Dex, baseHaveMap.Int)
        if swapEnv and type(swapEnv.requirementsTable) == "table" then
            local baseDefByEntry = nil
            local baseReqTable = effBaseEnv and type(effBaseEnv.requirementsTable) == "table" and effBaseEnv.requirementsTable or nil
            if baseReqTable then
                baseDefByEntry = {}
                local bModDB = effBaseEnv.player and effBaseEnv.player.modDB
                local bIgnore = bModDB and bModDB:Flag(nil, "IgnoreAttributeRequirements") or false
                local bGemHigh = bModDB and bModDB:Flag(nil, "GemAttributeRequirementsSatisfiedByHighestAttribute") or false
                local bStrMelee = bModDB and bModDB:Flag(nil, "StrengthSatisfiesMeleeWeaponsAndSkills") or false
                for _, bSrc in ipairs(baseReqTable) do
                    if type(bSrc) == "table" then
                        local bKey1, bKey2 = nil, nil
                        if bSrc.source == "Item" then
                            bKey1 = "Item:" .. tostring(bSrc.sourceSlot or "")
                        elseif bSrc.source == "Gem" then
                            bKey1 = bSrc.sourceGem
                            if bSrc.sourceGem then
                                bKey2 = "Gem:" .. tostring(bSrc.sourceGem.nameSpec or "") .. ":" .. tostring(bSrc.sourceGem.level or "")
                            end
                        elseif bSrc.source == "Support Gems" then
                            bKey1 = "Support Gems"
                        end
                        local bIsMelee = is_req_source_melee(b, bSrc)
                        local defRec = { Str = 0, Dex = 0, Int = 0 }
                        if not bIgnore then
                            for _, attr in ipairs({ "Str", "Dex", "Int" }) do
                                local bReq = compute_req_table_entry_req(bSrc, attr, baseOut)
                                if bReq > 0 then
                                    local bEffHave = baseHaveMap[attr]
                                    if bGemHigh and (bSrc.source == "Gem" or bSrc.source == "Support Gems") then
                                        bEffHave = highBase
                                    end
                                    if bStrMelee and attr ~= "Str" and bIsMelee then
                                        bEffHave = math.max(bEffHave, baseHaveMap.Str)
                                    end
                                    if bReq > bEffHave then
                                        defRec[attr] = bReq - bEffHave
                                    end
                                end
                            end
                        end
                        if bKey1 ~= nil then baseDefByEntry[bKey1] = defRec end
                        if bKey2 ~= nil and baseDefByEntry[bKey2] == nil then baseDefByEntry[bKey2] = defRec end
                    end
                end
            end

            local worstByAttr = {}
            for _, reqSrc in ipairs(swapEnv.requirementsTable) do
                if type(reqSrc) == "table" then
                    local isCartItem = (reqSrc.source == "Item" and (appliedItemSet[reqSrc.sourceItem] or appliedBySlot[reqSrc.sourceSlot] ~= nil))
                    local srcIsMelee = is_req_source_melee(b, reqSrc)
                    local baseRec = nil
                    if not isCartItem and baseDefByEntry then
                        if reqSrc.source == "Item" then
                            baseRec = baseDefByEntry["Item:" .. tostring(reqSrc.sourceSlot or "")]
                        elseif reqSrc.source == "Gem" then
                            baseRec = (reqSrc.sourceGem and baseDefByEntry[reqSrc.sourceGem])
                                or (reqSrc.sourceGem and baseDefByEntry["Gem:" .. tostring(reqSrc.sourceGem.nameSpec or "") .. ":" .. tostring(reqSrc.sourceGem.level or "")])
                        elseif reqSrc.source == "Support Gems" then
                            baseRec = baseDefByEntry["Support Gems"]
                        end
                    end
                    for _, attr in ipairs({ "Str", "Dex", "Int" }) do
                        local reqVal = compute_req_table_entry_req(reqSrc, attr, newOut)
                        if reqVal > 0 then
                            local effHave = newHaveMap[attr]
                            if gemHighestAttr and (reqSrc.source == "Gem" or reqSrc.source == "Support Gems") then
                                effHave = highNew
                            end
                            if strSatisfiesMelee and attr ~= "Str" and srcIsMelee then
                                effHave = math.max(effHave, newHaveMap.Str)
                            end
                            if reqVal > effHave then
                                local deficit = reqVal - effHave
                                local baseDef = 0
                                if not isCartItem then
                                    if baseRec then
                                        baseDef = baseRec[attr] or 0
                                    elseif not baseDefByEntry then
                                        local bEffH = baseHaveMap[attr]
                                        if gemHighestAttr and (reqSrc.source == "Gem" or reqSrc.source == "Support Gems") then
                                            bEffH = highBase
                                        end
                                        if strSatisfiesMelee and attr ~= "Str" and srcIsMelee then
                                            bEffH = math.max(bEffH, baseHaveMap.Str)
                                        end
                                        baseDef = math.max(0, baseReqFallback[attr] - bEffH)
                                    end
                                end
                                if isCartItem or deficit > baseDef then
                                    local prevW = worstByAttr[attr]
                                    if not prevW or deficit > prevW.deficit then
                                        worstByAttr[attr] = { deficit = deficit, have = effHave, req = reqVal, src = reqSrc }
                                    end
                                end
                            end
                        end
                    end
                end
            end
            for _, attr in ipairs({ "Str", "Dex", "Int" }) do
                local w = worstByAttr[attr]
                if w then
                    flags.hasAttrBlocker = true
                    warnings[#warnings + 1] = string.format(
                        "Short -%d %s for %s (have %d / need %d)",
                        w.deficit, attr, req_source_label(w.src), w.have, w.req
                    )
                end
            end
        end
    end

    -- Spirit strict reservation check
    local strictNew = newMetrics.spiritUnreservedStrict
    local strictBase = baseMetrics.spiritUnreservedStrict
    if strictNew < 0 and (strictBase >= 0 or strictNew < strictBase) then
        flags.hasSpiritBlocker = true
        warnings[#warnings + 1] = string.format("Spirit shortfall (%d unreserved strict) — disables an active Spirit buff!", strictNew)
    elseif newMetrics.spiritUnreserved < 0 and newMetrics.spiritUnreserved < baseMetrics.spiritUnreserved then
        flags.hasSpiritBlocker = true
        warnings[#warnings + 1] = string.format("Spirit shortfall (%d unreserved) — disables an active Spirit buff!", newMetrics.spiritUnreserved)
    end

    -- Resistance cap breaks (never false-trigger on +Maximum Resistance when remaining >= prior cap!)
    do
        local isCI = (newOut and newOut.ChaosInoculation == true)
            or (baseOut and baseOut.ChaosInoculation == true)
            or (newMetrics.life == 1 and newMetrics.chaosRes >= 100)
        local resChecks = {
            { name = "Fire", bVal = baseMetrics.fireRes, nVal = newMetrics.fireRes, bCap = baseMetrics.fireResMax, nCap = newMetrics.fireResMax, allowBelow = true },
            { name = "Cold", bVal = baseMetrics.coldRes, nVal = newMetrics.coldRes, bCap = baseMetrics.coldResMax, nCap = newMetrics.coldResMax, allowBelow = true },
            { name = "Lightning", bVal = baseMetrics.lightRes, nVal = newMetrics.lightRes, bCap = baseMetrics.lightResMax, nCap = newMetrics.lightResMax, allowBelow = true },
        }
        if not isCI then
            resChecks[4] = { name = "Chaos", bVal = baseMetrics.chaosRes, nVal = newMetrics.chaosRes, bCap = baseMetrics.chaosResMax, nCap = newMetrics.chaosResMax, allowBelow = false }
        end
        local totalResPen = 0.0
        for _, rc in ipairs(resChecks) do
            local effCap = math.min(rc.bCap, rc.nCap)
            if rc.bVal >= rc.bCap and rc.nVal < effCap then
                flags.breaksResistCap = true
                totalResPen = totalResPen + math.max(12.0, math.min(24.0, (effCap - rc.nVal) * 0.50))
                warnings[#warnings + 1] = string.format("Breaks %s Resistance cap (%d%% → %d%%)", rc.name, rc.bVal, rc.nVal)
            elseif rc.allowBelow and rc.bVal < rc.bCap and (rc.nVal - rc.bVal) <= -10 then
                flags.breaksResistCap = true
                totalResPen = totalResPen + math.min(20.0, (rc.bVal - rc.nVal) * 0.40)
                warnings[#warnings + 1] = string.format("Drops %s Resistance (%d%% → %d%%, below %d%% cap)", rc.name, rc.bVal, rc.nVal, rc.nCap)
            end
        end
        flags.resPenalty = math.min(28.0, totalResPen)
    end

    -- Main skill disabled / Unreserved Life / Mana / Uncastable Skill Costs / EternalLife / Severe Mana Drain
    do
        local mainSkillNew = swapEnv and swapEnv.player and swapEnv.player.mainSkill
        local disableReason = mainSkillNew and mainSkillNew.disableReason
        local baseDisable = effBaseEnv and effBaseEnv.player and effBaseEnv.player.mainSkill and effBaseEnv.player.mainSkill.disableReason
        if (disableReason and disableReason ~= "" and (not baseDisable or baseDisable == ""))
            or ((baseDpsVal or 0) > 0.1 and (newDpsVal or 0) <= 0.01)
        then
            flags.disablesMainSkill = true
            warnings[#warnings + 1] = (disableReason and disableReason ~= "")
                and ("Main skill disabled (" .. disableReason .. ")")
                or "Main skill cannot be used with combined gear"
        end
        local newLifeUnres = safe_num(newOut and newOut.LifeUnreserved, newMetrics.life)
        local baseLifeUnres = safe_num(baseOut and baseOut.LifeUnreserved, baseMetrics.life)
        if newOut and newOut.LifeUnreserved ~= nil and newLifeUnres <= 0 and baseLifeUnres > 0 then
            flags.unreservedLifeZero = true
            warnings[#warnings + 1] = string.format("Unreserved Life drops to %d — build cannot survive!", math.floor(newLifeUnres + 0.5))
        end
        local newManaUnres = (newOut and newOut.ManaUnreserved ~= nil) and safe_num(newOut.ManaUnreserved, newMetrics.mana) or safe_num(newMetrics.manaUnreserved, newMetrics.mana)
        local baseManaUnres = (baseOut and baseOut.ManaUnreserved ~= nil) and safe_num(baseOut.ManaUnreserved, baseMetrics.mana) or safe_num(baseMetrics.manaUnreserved, baseMetrics.mana)
        if newManaUnres < 0 and (baseManaUnres >= 0 or newManaUnres < baseManaUnres) then
            flags.hasManaBlocker = true
            warnings[#warnings + 1] = string.format("Unreserved Mana shortfall (%d) — disables reserved skills!", math.floor(newManaUnres + 0.5))
        end
        local newManaCost = safe_num(newOut and newOut.ManaCost, 0)
        local baseManaCost = safe_num(baseOut and baseOut.ManaCost, 0)
        local newPayable = (newOut and newOut.ManaCostPayablePool ~= nil) and safe_num(newOut.ManaCostPayablePool, newManaUnres) or newManaUnres
        local basePayable = (baseOut and baseOut.ManaCostPayablePool ~= nil) and safe_num(baseOut.ManaCostPayablePool, baseManaUnres) or baseManaUnres
        if newManaCost > 0 and newManaCost > newPayable then
            local newManaCostDef = newManaCost - newPayable
            local baseManaCostDef = math.max(0, baseManaCost - basePayable)
            if baseManaCostDef <= 0 or newManaCostDef > baseManaCostDef + 0.01 then
                flags.hasManaBlocker = true
                warnings[#warnings + 1] = string.format(
                    "Main skill uncastable: Mana cost %d exceeds payable Mana pool %d",
                    math.floor(newManaCost + 0.5), math.floor(newPayable + 0.5)
                )
            end
        end
        local newLifeCost = safe_num(newOut and newOut.LifeCost, 0)
        local baseLifeCost = safe_num(baseOut and baseOut.LifeCost, 0)
        if newLifeCost > 0 and newLifeCost >= newLifeUnres then
            local baseLifeBlocked = (baseLifeCost > 0 and baseLifeCost >= baseLifeUnres)
            if (not baseLifeBlocked) or ((newLifeCost - newLifeUnres) > (baseLifeCost - baseLifeUnres) + 0.01) then
                flags.disablesMainSkill = true
                warnings[#warnings + 1] = string.format(
                    "Main skill uncastable: Life cost %d meets/exceeds unreserved Life %d",
                    math.floor(newLifeCost + 0.5), math.floor(newLifeUnres + 0.5)
                )
            end
        end
        local newHasEternal = modDB and modDB:Flag(nil, "EternalLife") == true
        local newEsVal = safe_num(newOut and newOut.EnergyShield, newMetrics.energyShield or 0)
        if newHasEternal and newLifeCost > 0 and newEsVal > 0 then
            local baseModDB = effBaseEnv and effBaseEnv.player and effBaseEnv.player.modDB
            local baseHasEternal = baseModDB and baseModDB:Flag(nil, "EternalLife") == true
            local baseEsVal = safe_num(baseOut and baseOut.EnergyShield, baseMetrics.energyShield or 0)
            local baseEternalBlocked = baseHasEternal and baseLifeCost > 0 and baseEsVal > 0
            if not baseEternalBlocked then
                flags.disablesMainSkill = true
                warnings[#warnings + 1] = "Main skill uncastable: Eternal Life prevents paying Life cost while you have Energy Shield"
            end
        end
        local baseManaNet = safe_num(baseMetrics.manaSustainNet, 0)
        local afterManaNet = safe_num(newMetrics.manaSustainNet, 0)
        if (baseManaNet - afterManaNet) >= 35.0 and afterManaNet < -10.0 then
            flags.hasSevereManaDrain = true
            warnings[#warnings + 1] = "Severe mana drain (" .. tostring(math.floor(afterManaNet)) .. "/s — OOM risk)"
        end
    end

    -- Worst Max Hit / Boots MS / Spirit & Totem Limit Bonuses / Unparsed Mods
    local worstPct = compute_pct_delta(baseMetrics.worstMaxHit, newMetrics.worstMaxHit)
    if (baseMetrics.worstMaxHit or 0) > 0 and worstPct <= -12.0 then
        flags.dropsMaxHit = true
        warnings[#warnings + 1] = "Max hit drops " .. tostring(math.floor(worstPct)) .. "% (higher one-shot risk)"
    end
    if appliedBySlot["Boots"] then
        local msD = round_n((newMetrics.moveSpeedPct or 0) - (baseMetrics.moveSpeedPct or 0), 1)
        if msD <= -10.0 then
            warnings[#warnings + 1] = string.format("Loses %.0f%% Movement Speed", math.abs(msD))
        end
    end
    local hasSpiritOrMinion, hasTotem = detect_build_spirit_minion_totem_flags(b, baseOut, baseMetrics)
    local deltaSpirit = math.floor(((newMetrics.spirit or 0) - (baseMetrics.spirit or 0)) + 0.5)
    if deltaSpirit >= 15 and (hasSpiritOrMinion or hasTotem) then
        flags.spiritGainBonus = math.min(12.0, deltaSpirit * 0.25)
        warnings[#warnings + 1] = "+" .. tostring(deltaSpirit) .. " Spirit (extra minion/aura capacity)"
    end
    if hasTotem then
        local totemOutDelta = math.floor((safe_num(newOut and newOut.ActiveTotemLimit, 0) - safe_num(baseOut and baseOut.ActiveTotemLimit, 0)) + 0.5)
        local totemItemDelta = 0
        for _, ap in ipairs(appliedList) do
            totemItemDelta = totemItemDelta + (item_bonus_totem_limit(ap.item) - item_bonus_totem_limit(ap.prevItem))
        end
        local totemDelta = math.max(totemOutDelta, totemItemDelta)
        if totemDelta >= 1 then
            flags.totemLimitBonus = 14.0 * math.min(totemDelta, 2)
            warnings[#warnings + 1] = "+" .. tostring(totemDelta) .. " Max Totems"
        end
    end
    if flags.unparsedCnt > 0 then
        warnings[#warnings + 1] = string.format("%d mod(s) not simulated by PoB2 across cart items", flags.unparsedCnt)
    end
    return warnings, flags
end

-- Simulates up to 12 candidate items equipped SIMULTANEOUSLY in ONE non-destructive PoB2 pass!
function ARC_BRIDGE.compare_items_multi(req)
    local t0 = GetTime()
    req = type(req) == "table" and req or {}
    local b = __mainObject__.main.modes["BUILD"]
    if not ARC_BRIDGE.state.calcFunc or not ARC_BRIDGE.state.calcBase then
        refresh_warm_calculators()
    end

    local itemsIn = type(req.items) == "table" and req.items or {}
    local baseMetrics = extract_output_metrics(ARC_BRIDGE.state.calcBase, ARC_BRIDGE.state.mainEnv)
    if #itemsIn == 0 then
        return {
            ok = false,
            error = "Virtual Cart is empty",
            appliedCount = 0,
            items = {},
            baseMetrics = baseMetrics,
            calcMs = safe_u32(GetTime() - t0),
        }
    end

    local simFair = (req.simulateFairSockets == true)
    local autoMaxQuality
    if req.autoMaxQuality ~= nil then
        autoMaxQuality = (req.autoMaxQuality == true)
    else
        autoMaxQuality = simFair
    end
    local maxN = math.min(#itemsIn, 12)

    local parsedEntries = {}
    local slotReports = {}
    local usedSlots = {}
    for i = 1, maxN do
        local entry = itemsIn[i]
        local cid = opt_str(entry and entry.id) or tostring(i)
        local rawText = normalize_requirements_block(opt_str(entry and entry.rawText) or "")
        local rawSlot = opt_str(entry and entry.slotName)
        if rawText == "" then
            slotReports[#slotReports + 1] = { id = cid, slotName = rawSlot or "", itemName = "", equippedName = "", ok = false, fairNotes = {}, error = "Empty item text" }
        elseif has_unidentified_line(rawText) then
            slotReports[#slotReports + 1] = { id = cid, slotName = rawSlot or "", itemName = "Unidentified", equippedName = "", ok = false, fairNotes = {}, error = "Item is Unidentified" }
        else
            local okP, it = pcall(function() return new("Item"):Item(rawText) end)
            if not okP or not it or not it.base then
                slotReports[#slotReports + 1] = { id = cid, slotName = rawSlot or "", itemName = "", equippedName = "", ok = false, fairNotes = {}, error = "PoB2 could not parse item" }
            else
                local resolvedSlot = resolve_multi_slot_name(b, it, rawSlot, usedSlots)
                if not resolvedSlot or not b.itemsTab.slots[resolvedSlot] then
                    slotReports[#slotReports + 1] = {
                        id = cid, slotName = rawSlot or "", itemName = it.title or it.name or it.baseName or "",
                        equippedName = "", ok = false, fairNotes = {}, error = "No valid equipment slot for item",
                    }
                else
                    local pInfo = extract_parsed_item_info(it)
                    local slotObj = b.itemsTab.slots[resolvedSlot]
                    local curIt = slotObj and slotObj.selItemId and b.itemsTab.items[slotObj.selItemId]
                    local eqName = curIt and (curIt.name or curIt.title or curIt.baseName) or "(Empty)"
                    local prio = 1
                    if resolvedSlot:match("^Weapon 1") then prio = 0
                    elseif resolvedSlot:match("^Jewel") or resolvedSlot:find("Jewel Socket", 1, true) then prio = 2 end
                    usedSlots[resolvedSlot] = true
                    local replacedIdx = nil
                    for k = 1, #parsedEntries do
                        if parsedEntries[k].slotName == resolvedSlot then replacedIdx = k; break end
                    end
                    local rec = {
                        id = cid,
                        slotName = resolvedSlot,
                        rawText = rawText,
                        item = it,
                        prevItem = curIt,
                        itemName = it.title or it.name or it.baseName or "",
                        equippedName = eqName,
                        fairNotes = {},
                        unparsedCnt = pInfo.unparsedModCount or 0,
                        prio = prio,
                        order = i,
                    }
                    if replacedIdx then
                        parsedEntries[replacedIdx] = rec
                    else
                        parsedEntries[#parsedEntries + 1] = rec
                    end
                end
            end
        end
    end

    if #parsedEntries == 0 then
        return {
            ok = false,
            error = "No valid items could be parsed for multi-slot simulation",
            appliedCount = 0,
            items = slotReports,
            baseMetrics = baseMetrics,
            calcMs = safe_u32(GetTime() - t0),
        }
    end

    table.sort(parsedEntries, function(a, c)
        if a.prio ~= c.prio then return a.prio < c.prio end
        return a.order < c.order
    end)

    -- Prepare Fair Compare mutations with cart-wide Limited-to-N augment tracking
    if simFair or autoMaxQuality then
        local cartReplacedSlots = {}
        local cartCommittedLimits = {}
        for _, rec in ipairs(parsedEntries) do
            cartReplacedSlots[rec.slotName] = true
            if type(rec.item.runes) == "table" then
                for _, rn in ipairs(rec.item.runes) do
                    if type(rn) == "string" and rn ~= "" and rn ~= "None" then
                        local lkey, lim = rune_limit_key(b, rec.item, rn)
                        if lim and lim > 0 then
                            cartCommittedLimits[lkey] = (cartCommittedLimits[lkey] or 0) + 1
                        end
                    end
                end
            end
        end
        for _, rec in ipairs(parsedEntries) do
            local simIt, fNotes = prepare_multi_fair_item(
                b, rec.rawText, rec.item, rec.slotName, autoMaxQuality, simFair, cartReplacedSlots, cartCommittedLimits
            )
            rec.item = simIt
            rec.itemName = simIt.title or simIt.name or simIt.baseName or ""
            rec.fairNotes = fNotes
        end
    end

    local useFull = has_multi_full_dps(b)
    local bossBaseDps = (ARC_BRIDGE.state.bossBaseEval and safe_num(ARC_BRIDGE.state.bossBaseEval.dps, 0) > 0.1)
        and ARC_BRIDGE.state.bossBaseEval.dps or nil
    local bossIdx = ARC_BRIDGE.state.bossSkillIndex
    local clearWs = get_skill_group_weapon_set(b, ARC_BRIDGE.state.clearSkillIndex or b.mainSocketGroup or 1)

    local savedSlots = {}
    local savedSpecJewels = {}
    local tempIds = {}
    local appliedList = {}
    local function save_slot_once(sName)
        if savedSlots[sName] then return end
        local sl = b.itemsTab.slots[sName]
        if sl then
            local ais = b.itemsTab.activeItemSet
            local aisEntry = ais and ais[sName]
            savedSlots[sName] = {
                slot = sl,
                prevSelId = sl.selItemId,
                prevActive = sl.active,
                aisEntry = aisEntry,
                prevAisSelId = aisEntry and aisEntry.selItemId or nil,
                prevAisActive = aisEntry and aisEntry.active or nil,
            }
            if sl.nodeId and b.spec and b.spec.jewels and savedSpecJewels[sl.nodeId] == nil then
                savedSpecJewels[sl.nodeId] = b.spec.jewels[sl.nodeId] or false
            end
        end
    end
    local function set_slot_item(sName, itemId, activeVal)
        local sl = b.itemsTab.slots[sName]
        if sl then
            sl.selItemId = itemId
            if activeVal ~= nil then sl.active = activeVal end
        end
        local sv = savedSlots[sName]
        if sv and sv.aisEntry then
            sv.aisEntry.selItemId = itemId
            if activeVal ~= nil then sv.aisEntry.active = activeVal end
        end
        if sl and sl.nodeId and b.spec and b.spec.jewels then
            b.spec.jewels[sl.nodeId] = (itemId and itemId ~= 0) and itemId or nil
        end
    end

    local nextTempId = 900001
    local function alloc_temp_id()
        while b.itemsTab.items[nextTempId] ~= nil do
            nextTempId = nextTempId + 1
        end
        local id = nextTempId
        nextTempId = nextTempId + 1
        tempIds[#tempIds + 1] = id
        return id
    end

    local effBaseOut = ARC_BRIDGE.state.calcBase
    local effBaseEnv = ARC_BRIDGE.state.mainEnv
    local effBaseMetrics = baseMetrics
    local effBossBaseDps = bossBaseDps
    local newOut, swapEnv, bossEval, newMetrics = nil, nil, nil, nil
    local warnings, flags = {}, {}
    local multiUnequipsOff, offMsg = false, nil

    local okRun, errRun = pcall(function()
        local appliedSlotSet = {}
        local appliedTargetState = {}
        local w1ToCheck = {}
        local w1CheckSeen = {}
        local function queue_w1_check(w1Name, w1Item)
            if w1Name and w1Item and not w1CheckSeen[w1Name] then
                w1CheckSeen[w1Name] = true
                w1ToCheck[#w1ToCheck + 1] = { slotName = w1Name, item = w1Item }
            end
        end

        -- Validate against ACTUAL build flags (NO permissiveFlags!) with activeItemSet synced
        -- so Weapon 1 + Weapon 2 combos are validated accurately against real build keystones!
        for _, rec in ipairs(parsedEntries) do
            local sl = b.itemsTab.slots[rec.slotName]
            local valid = false
            if sl and not sl.inactive then
                local shownOk = true
                if not sl.weaponSet and type(sl.shown) == "function" then
                    local okSh, sh = pcall(sl.shown)
                    if okSh and not sh then shownOk = false end
                end
                if shownOk then
                    local warstaffFocusBlock = false
                    if rec.slotName:match("^Weapon 2") and (rec.item.type == "Focus" or (rec.item.base and rec.item.base.type == "Focus")) then
                        local w1Name = rec.slotName:gsub("^Weapon 2", "Weapon 1")
                        local w1Slot = b.itemsTab.slots[w1Name]
                        local w1Item = w1Slot and w1Slot.selItemId and b.itemsTab.items[w1Slot.selItemId]
                        if w1Item and w1Item.base and (w1Item.base.type == "Quarterstaff" or (w1Item.base.type == "Staff" and w1Item.base.subType == "Warstaff")) then
                            warstaffFocusBlock = true
                        end
                    end
                    if not warstaffFocusBlock then
                        local okV, isV = pcall(function() return b.itemsTab:IsItemValidForSlot(rec.item, rec.slotName) end)
                        valid = (okV and isV == true)
                    end
                end
            end
            if not valid then
                slotReports[#slotReports + 1] = {
                    id = rec.id, slotName = rec.slotName, itemName = rec.itemName,
                    equippedName = rec.equippedName, ok = false, fairNotes = rec.fairNotes,
                    error = "Item is not valid for slot " .. rec.slotName,
                }
            else
                save_slot_once(rec.slotName)
                local tid = alloc_temp_id()
                b.itemsTab.items[tid] = rec.item
                local isBuff = (rec.item.type == "Flask" or rec.item.type == "Charm")
                set_slot_item(rec.slotName, tid, isBuff and true or nil)
                appliedTargetState[rec.slotName] = { id = tid, active = isBuff and true or nil }
                appliedSlotSet[rec.slotName] = rec
                appliedList[#appliedList + 1] = rec
                if rec.slotName:match("^Weapon 1") then
                    queue_w1_check(rec.slotName, rec.item)
                elseif rec.slotName:match("^Weapon 2") then
                    local w1N = rec.slotName:gsub("^Weapon 2", "Weapon 1")
                    local w1S = b.itemsTab.slots[w1N]
                    local w1It = w1S and w1S.selItemId and b.itemsTab.items[w1S.selItemId]
                    if w1It then queue_w1_check(w1N, w1It) end
                end
                slotReports[#slotReports + 1] = {
                    id = rec.id, slotName = rec.slotName, itemName = rec.itemName,
                    equippedName = rec.equippedName, ok = true, fairNotes = rec.fairNotes,
                }
            end
        end

        if #appliedList == 0 then
            error("No cart items could be validly equipped")
        end

        -- Always mirror Weapon 1 / Weapon 2 into Swap slots when mirroredSwapSlots is active
        -- (NOT gated on useFull — fixes 0% Boss DPS delta on Set I Clear / Set II Boss builds!)
        if ARC_BRIDGE.state.mirroredSwapSlots == true then
            for _, baseS in ipairs({ "Weapon 1", "Weapon 2" }) do
                local twinS = baseS .. " Swap"
                if appliedSlotSet[baseS] and not appliedSlotSet[twinS] then
                    local bs = b.itemsTab.slots[baseS]
                    local ts = b.itemsTab.slots[twinS]
                    if bs and ts and savedSlots[baseS] and ts.selItemId == savedSlots[baseS].prevSelId then
                        save_slot_once(twinS)
                        set_slot_item(twinS, bs.selItemId, nil)
                        appliedTargetState[twinS] = { id = bs.selItemId, active = nil }
                        if baseS == "Weapon 1" then
                            queue_w1_check(twinS, appliedSlotSet[baseS].item)
                        end
                    end
                end
            end
        end

        -- Enforce Weapon 1* / Weapon 2* offhand compatibility on EVERY applied AND mirrored Weapon 1* slot!
        for _, chk in ipairs(w1ToCheck) do
            local unOff, _, msgOff = check_weapon1_offhand_compat(b, chk.item, chk.slotName, nil)
            if unOff then
                multiUnequipsOff = true
                if not offMsg and msgOff then offMsg = msgOff end
                local w2Name = chk.slotName:gsub("^Weapon 1", "Weapon 2")
                local w2 = b.itemsTab.slots[w2Name]
                if w2 and w2.selItemId and w2.selItemId ~= 0 then
                    save_slot_once(w2Name)
                    set_slot_item(w2Name, 0, nil)
                    appliedTargetState[w2Name] = { id = 0, active = nil }
                end
            end
        end

        -- Detect non-clear Weapon Set cart (e.g. Swap-only) and inactive Flask/Charm baseline parity
        local cartWepWs = nil
        local mixedWepWs = false
        local needsActiveBuffBase = false
        for _, ap in ipairs(appliedList) do
            local sWs = weapon_set_of_slot_name(ap.slotName)
            if sWs ~= nil then
                if cartWepWs == nil then cartWepWs = sWs
                elseif cartWepWs ~= sWs then mixedWepWs = true end
            end
            if (ap.item.type == "Flask" or ap.item.type == "Charm")
                and savedSlots[ap.slotName]
                and savedSlots[ap.slotName].prevSelId and savedSlots[ap.slotName].prevSelId > 0
                and not savedSlots[ap.slotName].prevActive
            then
                needsActiveBuffBase = true
            end
        end
        local crossWeaponSet = (not mixedWepWs) and (cartWepWs ~= nil) and (cartWepWs ~= clearWs)
        local wsSkillIdx = crossWeaponSet and find_skill_for_weapon_set(b, cartWepWs, bossIdx) or nil
        local activeWs = crossWeaponSet and cartWepWs or clearWs
        local calcOv = {}
        if crossWeaponSet then
            calcOv.weaponSet = cartWepWs
            if wsSkillIdx then calcOv.mainSocketGroup = wsSkillIdx end
        end

        local bossCalcOv = {}
        local needsBossWsBase = false
        if bossBaseDps and bossBaseDps > 0.1 and bossIdx and crossWeaponSet then
            local origBossWs, bossInAll = get_skill_group_weapon_set(b, bossIdx)
            if bossInAll and origBossWs ~= cartWepWs then
                bossCalcOv.weaponSet = cartWepWs
                needsBossWsBase = true
            end
        end

        if crossWeaponSet or needsActiveBuffBase then
            -- Temporarily restore previous item IDs (keeping replaced Flask/Charm slots active) to compute true baseline!
            for sN, sv in pairs(savedSlots) do
                local keepActive = (appliedTargetState[sN] and appliedTargetState[sN].active == true) and true or sv.prevActive
                set_slot_item(sN, sv.prevSelId, keepActive)
            end
            local bOutEff, bEnvEff = run_calc_with_env(b, calcOv, useFull, false)
            if bOutEff then
                effBaseOut = bOutEff
                effBaseEnv = bEnvEff or effBaseEnv
                effBaseMetrics = extract_output_metrics(bOutEff, bEnvEff or ARC_BRIDGE.state.mainEnv)
            end
            if bossBaseDps and bossBaseDps > 0.1 and bossIdx and (needsActiveBuffBase or needsBossWsBase) then
                local okBB, bBaseRes = pcall(eval_boss_skill, b, bossCalcOv)
                if okBB and bBaseRes and bBaseRes.dps then
                    effBossBaseDps = bBaseRes.dps
                end
            end
            -- Re-apply cart item IDs cleanly
            for sN, st in pairs(appliedTargetState) do
                set_slot_item(sN, st.id, st.active)
            end
        end

        newOut, swapEnv = run_calc_with_env(b, calcOv, useFull, false)
        if effBossBaseDps and effBossBaseDps > 0.1 and bossIdx then
            local okB, bRes = pcall(eval_boss_skill, b, bossCalcOv)
            if okB and bRes then bossEval = bRes end
        end

        newMetrics = extract_output_metrics(newOut, swapEnv or ARC_BRIDGE.state.mainEnv)
        local basePrim = effective_primary_dps(effBaseMetrics, useFull)
        local newPrim = effective_primary_dps(newMetrics, useFull)
        warnings, flags = collect_multi_warnings(
            b, appliedList, effBaseOut, newOut, effBaseMetrics, newMetrics, swapEnv,
            basePrim, newPrim, multiUnequipsOff, offMsg, effBaseEnv, activeWs
        )
    end)

    -- UNCONDITIONAL RESTORATION — never leave a single slot, activeItemSet entry, or temp item mutated!
    for _, sv in pairs(savedSlots) do
        sv.slot.selItemId = sv.prevSelId
        sv.slot.active = sv.prevActive
        if sv.aisEntry then
            sv.aisEntry.selItemId = sv.prevAisSelId
            sv.aisEntry.active = sv.prevAisActive
        end
    end
    if b.spec and b.spec.jewels then
        for nid, prevJ in pairs(savedSpecJewels) do
            b.spec.jewels[nid] = (prevJ == false) and nil or prevJ
        end
    end
    for _, tid in ipairs(tempIds) do
        b.itemsTab.items[tid] = nil
    end

    if not okRun or not newOut or not newMetrics then
        return {
            ok = false,
            error = tostring(errRun or "Multi-slot PoB2 simulation failed"),
            appliedCount = 0,
            items = slotReports,
            baseMetrics = baseMetrics,
            calcMs = safe_u32(GetTime() - t0),
        }
    end

    local basePrim = effective_primary_dps(effBaseMetrics, useFull)
    local newPrim = effective_primary_dps(newMetrics, useFull)
    local dpsDelta = round_n(newPrim - basePrim, 1)
    local dpsPct = compute_pct_delta(basePrim, newPrim)
    local bossDelta, bossPct = nil, nil
    if effBossBaseDps and effBossBaseDps > 0.1 and bossEval and bossEval.dps then
        bossDelta = round_n(bossEval.dps - effBossBaseDps, 1)
        bossPct = compute_pct_delta(effBossBaseDps, bossEval.dps)
    end
    local worstDelta = newMetrics.worstMaxHit - effBaseMetrics.worstMaxHit
    local worstPct = compute_pct_delta(effBaseMetrics.worstMaxHit, newMetrics.worstMaxHit)
    local ehpDelta, ehpPct, effEhpFallback = compute_effective_ehp_delta(
        effBaseOut, newOut, effBaseMetrics, newMetrics, worstPct
    )
    local msDelta = round_n((newMetrics.moveSpeedPct or 0) - (effBaseMetrics.moveSpeedPct or 0), 1)
    local hasAppliedBoots = false
    local allBuffItems = (#appliedList > 0)
    for _, ap in ipairs(appliedList) do
        if ap.slotName == "Boots" then hasAppliedBoots = true end
        if ap.item.type ~= "Flask" and ap.item.type ~= "Charm" then allBuffItems = false end
    end
    local isSingleDefOffhand = false
    if #appliedList == 1 then
        local singleIt = appliedList[1].item
        local sType = singleIt and (singleIt.type or (singleIt.base and singleIt.base.type)) or ""
        isSingleDefOffhand = (is_shield_type(sType, singleIt and singleIt.base) or sType == "Focus" or sType == "Sceptre")
    end
    flags.isDefensiveOffhand = isSingleDefOffhand
    flags.isBoots = hasAppliedBoots
    flags.moveSpeedDeltaPct = msDelta
    flags.effEhpFallbackPct = effEhpFallback
    local gradeSlot = (#appliedList == 1) and appliedList[1].slotName or "Cart"
    local verdict, composite, tradeoffWarn = grade_delta(dpsPct, bossPct, ehpPct, worstPct, gradeSlot, flags)
    if tradeoffWarn then
        warnings[#warnings + 1] = tradeoffWarn
    end

    local slotLabels = {}
    for _, ap in ipairs(appliedList) do slotLabels[#slotLabels + 1] = ap.slotName end
    local combinedDelta = {
        slotName = string.format("Cart (%d)", #appliedList),
        equippedName = table.concat(slotLabels, " + "),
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
        manaDelta = safe_i64((newMetrics.mana or 0) - (effBaseMetrics.mana or 0)),
        armourDelta = newMetrics.armour - effBaseMetrics.armour,
        evasionDelta = newMetrics.evasion - effBaseMetrics.evasion,
        evadeChanceDelta = round_n(newMetrics.evadeChance - effBaseMetrics.evadeChance, 1),
        deflectChanceDelta = round_n(newMetrics.deflectChance - effBaseMetrics.deflectChance, 1),
        blockChanceDelta = round_n((newMetrics.blockChance or 0) - (effBaseMetrics.blockChance or 0), 1),
        fireResDelta = newMetrics.fireRes - effBaseMetrics.fireRes,
        coldResDelta = newMetrics.coldRes - effBaseMetrics.coldRes,
        lightResDelta = newMetrics.lightRes - effBaseMetrics.lightRes,
        chaosResDelta = newMetrics.chaosRes - effBaseMetrics.chaosRes,
        spiritDelta = newMetrics.spirit - effBaseMetrics.spirit,
        spiritUnreservedDelta = safe_i64(
            (newMetrics.spiritUnreservedStrict or newMetrics.spiritUnreserved or 0)
            - (effBaseMetrics.spiritUnreservedStrict or effBaseMetrics.spiritUnreserved or 0)
        ),
        manaSustainNetDelta = round_n(
            (newMetrics.manaSustainNet or newMetrics.manaNetPerSec or 0)
            - (effBaseMetrics.manaSustainNet or effBaseMetrics.manaNetPerSec or 0),
            1
        ),
        lifeRegenNetDelta = round_n(
            ((newMetrics.lifeRegenNet ~= nil) and newMetrics.lifeRegenNet or (newMetrics.lifeRegen or 0))
            - ((effBaseMetrics.lifeRegenNet ~= nil) and effBaseMetrics.lifeRegenNet or (effBaseMetrics.lifeRegen or 0)),
            1
        ),
        moveSpeedDeltaPct = msDelta,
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
        unparsedModCount = safe_u32(flags.unparsedCnt or 0),
        isBuffItem = allBuffItems,
        warnings = warnings,
        afterMetrics = newMetrics,
    }

    ARC_BRIDGE.state.totalCalcs = ARC_BRIDGE.state.totalCalcs + 1
    if ARC_BRIDGE.state.totalCalcs % 20 == 0 then
        collectgarbage("step", 200)
    end

    return {
        ok = true,
        appliedCount = #appliedList,
        items = slotReports,
        delta = combinedDelta,
        baseMetrics = effBaseMetrics,
        calcMs = safe_u32(GetTime() - t0),
    }
end

-- Export shared internal helpers for downstream bridge modules
B.compute_pct_delta = compute_pct_delta
B.grade_delta = grade_delta
B.get_valid_candidate_slots = get_valid_candidate_slots
B.mode_weights_lua = mode_weights_lua
B.compute_goal_mode_bonus = compute_goal_mode_bonus
B.resolve_boss_rep_slot = resolve_boss_rep_slot
B.max_natural_sockets = max_natural_sockets
B.item_uses_soul_core = item_uses_soul_core
B.rune_limit_key = rune_limit_key
B.collect_equipped_augment_limits = collect_equipped_augment_limits
B.list_applicable_runes = list_applicable_runes
B.run_calc_with_env = run_calc_with_env
B.compute_effective_ehp_delta = compute_effective_ehp_delta
B.check_item_limit_blocker = check_item_limit_blocker
B.is_shield_type = is_shield_type
B.is_shield_item = is_shield_item
