-- Omen v7.3 - Embedded PoB2 Lua Bridge: Craft & Currency EV Simulator
local B = ... or (ARC_BRIDGE and ARC_BRIDGE._internal) or {}

local opt_str = B.opt_str
local opt_num = B.opt_num
local safe_num = B.safe_num
local safe_u32 = B.safe_u32
local safe_max_hit = B.safe_max_hit
local round_n = B.round_n
local normalize_slot_name = B.normalize_slot_name
local extract_output_metrics = B.extract_output_metrics
local eval_boss_skill = B.eval_boss_skill
local refresh_warm_calculators = B.refresh_warm_calculators
local compute_pct_delta = B.compute_pct_delta
local get_valid_candidate_slots = B.get_valid_candidate_slots
local resolve_boss_rep_slot = B.resolve_boss_rep_slot
local run_calc_with_env = B.run_calc_with_env
local compute_effective_ehp_delta = B.compute_effective_ehp_delta

local function first_positive(...)
    for i = 1, select("#", ...) do
        local v = safe_num(select(i, ...), 0)
        if v > 0 then
            return v
        end
    end
    return 0
end

local function resolve_raw_primary_dps(out, fallbackMetrics)
    if type(out) == "table" then
        local playerDps = first_positive(out.CombinedDPS, out.TotalDPS)
        local minionTbl = type(out.Minion) == "table" and out.Minion or nil
        local statSrc = out
        local baseComb = playerDps
        local baseTotal = safe_num(out.TotalDPS, 0)
        if minionTbl then
            local mTotal = safe_num(minionTbl.TotalDPS, 0)
            local mComb = first_positive(minionTbl.CombinedDPS, mTotal, minionTbl.TotalDotDPS, minionTbl.AverageDamage)
            if mComb > 0 and (baseComb <= 0 or mComb > baseComb) then
                statSrc = minionTbl
                baseComb = mComb
                baseTotal = (mTotal > 0) and mTotal or mComb
            end
        end

        if type(B.resolve_show_avg_combined_dps) == "function" then
            local resolved = B.resolve_show_avg_combined_dps(out, statSrc, baseComb, baseTotal, nil)
            if safe_num(resolved, 0) > 0 then
                return resolved
            end
        else
            local dotVal = first_positive(statSrc.TotalDotDPS, out.TotalDotDPS)
            local avgVal = first_positive(statSrc.AverageDamage, out.AverageDamage)
            local cullM = math.max(1.0, safe_num(statSrc.CullMultiplier, safe_num(out.CullMultiplier, 1.0)))
            local resM = safe_num(statSrc.ReservationDpsMultiplier, safe_num(out.ReservationDpsMultiplier, 1.0))
            if resM <= 0 then resM = 1.0 end
            if baseComb > 0 and dotVal > 0 and avgVal > 0 then
                local impaleVal = safe_num(statSrc.ImpaleDPS, 0)
                local combNoImpale = baseComb - (impaleVal * cullM * resM)
                local avgScaled = avgVal * cullM * resM
                local withDotScaled = (baseTotal + dotVal) * cullM * resM
                if math.abs(combNoImpale - avgScaled) < math.max(1.0, avgScaled * 0.01)
                    and (math.abs(combNoImpale - withDotScaled) > math.max(1.0, withDotScaled * 0.01)
                        or safe_num(statSrc.CombinedAvg, 0) > (avgVal + impaleVal + 1.0))
                then
                    local combinedAvgVal = safe_num(statSrc.CombinedAvg, 0)
                    if combinedAvgVal > 0 then
                        return combinedAvgVal * cullM * resM
                    end
                    return baseComb + (dotVal * cullM * resM)
                end
            end
            if baseComb > 0 then
                return baseComb
            end
            if dotVal > 0 then
                return dotVal * cullM * resM
            end
            if avgVal > 0 then
                return avgVal * cullM * resM
            end
        end

        local direct = first_positive(baseComb, statSrc.TotalDotDPS, out.TotalDotDPS, statSrc.AverageDamage, out.AverageDamage)
        if direct > 0 then
            return direct
        end
    end
    if type(fallbackMetrics) == "table" then
        local fb = first_positive(fallbackMetrics.combinedDps, fallbackMetrics.totalDps, fallbackMetrics.totalDotDps, fallbackMetrics.averageHit)
        if fb > 0 then
            return fb
        end
    end
    return 0
end

local function extract_light_def_metrics(o, baseHasMoM)
    o = type(o) == "table" and o or {}
    local pMax = safe_max_hit(o.PhysicalMaximumHitTaken)
    local fMax = safe_max_hit(o.FireMaximumHitTaken)
    local cMax = safe_max_hit(o.ColdMaximumHitTaken)
    local lMax = safe_max_hit(o.LightningMaximumHitTaken)
    local chMax = safe_max_hit(o.ChaosMaximumHitTaken)
    local worst = math.min(pMax, fMax, cMax, lMax, chMax)
    return {
        totalEhp = safe_max_hit(o.TotalEHP),
        worstMaxHit = worst,
        life = math.floor(safe_num(o.Life, 0) + 0.5),
        energyShield = math.floor(safe_num(o.EnergyShield, 0) + 0.5),
        mana = math.floor(safe_num(o.Mana, 0) + 0.5),
        manaUnreserved = math.floor(safe_num(o.ManaUnreserved, safe_num(o.Mana, 0)) + 0.5),
        ward = math.floor(safe_num(o.Ward, 0) + 0.5),
        hasMoM = (baseHasMoM == true)
            or (safe_num(o.sharedMindOverMatter, 0) > 0)
            or (o.AnySpecificMindOverMatter == true)
            or (o.OnlySharedMindOverMatter == true),
    }
end

local function compute_craft_ehp_pct_delta(baseOut, newOut, baseM, newM, baseEhp)
    local fn = compute_effective_ehp_delta or B.compute_effective_ehp_delta
    if fn and baseM and newM then
        local wPct = compute_pct_delta(baseM.worstMaxHit, newM.worstMaxHit)
        local _, ep = fn(baseOut, newOut, baseM, newM, wPct)
        return safe_num(ep, 0)
    end
    local bEhp = baseEhp or safe_max_hit((baseOut and baseOut.TotalEHP) or (baseM and baseM.totalEhp))
    local nEhp = safe_max_hit((newOut and newOut.TotalEHP) or (newM and newM.totalEhp))
    return (bEhp > 0.001) and compute_pct_delta(bEhp, nEhp) or 0
end

local function compute_dynamic_affix_limits(item, baseType, rarity)
    local isFlaskOrCharm = (baseType == "Flask" or baseType == "Charm")
    local isProsperosCoin = (baseType == "Prospero's Coin")
    local isJewel = (baseType == "Jewel")
    local maxP, maxS = 3, 3
    if isFlaskOrCharm or isProsperosCoin or rarity == "MAGIC" then
        maxP, maxS = 1, 1
    elseif isJewel then
        maxP, maxS = 2, 2
    end
    if rarity ~= "UNIQUE" and rarity ~= "RELIC" and type(item) == "table" then
        local dP, dS = 0, 0
        for _, list in ipairs({ item.implicitModLines, item.explicitModLines, item.runeModLines }) do
            if type(list) == "table" then
                for _, ml in ipairs(list) do
                    local ln = type(ml) == "table" and ml.line or nil
                    if type(ln) == "string" and ln ~= "" and ml.disabled ~= true then
                        local clean = ln:gsub("%b{}", ""):gsub("(%d+)%(%-?%d+%-?%d*%)", "%1")
                        for pDelta in clean:gmatch("([%+%-]%d+)%s+Prefix%s+Modifiers?") do
                            dP = dP + (tonumber(pDelta) or 0)
                        end
                        for sDelta in clean:gmatch("([%+%-]%d+)%s+Suffix%s+Modifiers?") do
                            dS = dS + (tonumber(sDelta) or 0)
                        end
                    end
                end
            end
        end
        maxP = math.max(0, maxP + dP)
        maxS = math.max(0, maxS + dS)
    end
    return maxP, maxS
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
        schemaVersion = 1,
        gamePatch = "",
        source = "pob2-eligibility-pool",
        updatedAt = "",
        weights = {},
        tagOverrides = {},
        count = 0,
        overrideCount = 0,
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
                local sv = type(obj) == "table" and opt_num(obj.schemaVersion) or nil
                if type(obj) == "table" and (sv == 1 or sv == 2) and type(obj.weights) == "table" then
                    local clean = {}
                    local cnt = 0
                    for k, v in pairs(obj.weights) do
                        local n = opt_num(v)
                        if type(k) == "string" and k ~= "" and n and n > 0 then
                            clean[k] = n
                            cnt = cnt + 1
                        end
                    end
                    local cleanOv = {}
                    local ovCnt = 0
                    if type(obj.tagOverrides) == "table" then
                        for mk, tMap in pairs(obj.tagOverrides) do
                            if type(mk) == "string" and mk ~= "" and type(tMap) == "table" then
                                local mOv = nil
                                for tk, tv in pairs(tMap) do
                                    local tn = opt_num(tv)
                                    if type(tk) == "string" and tk ~= "" and tn and tn > 0 then
                                        mOv = mOv or {}
                                        mOv[tk] = tn
                                    end
                                end
                                if mOv then
                                    cleanOv[mk] = mOv
                                    ovCnt = ovCnt + 1
                                end
                            end
                        end
                    end
                    local parsed = {
                        loaded = true,
                        schemaVersion = sv,
                        gamePatch = opt_str(obj.gamePatch) or "",
                        source = opt_str(obj.source) or "craft_weights.json",
                        updatedAt = opt_str(obj.updatedAt) or "",
                        weights = clean,
                        tagOverrides = cleanOv,
                        count = cnt,
                        overrideCount = ovCnt,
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
    return { ok = true, count = w.count, overrideCount = w.overrideCount, source = w.source, schemaVersion = w.schemaVersion }
end

local function normalize_mod_pattern(line)
    if type(line) ~= "string" then return "" end
    local s = line:gsub("{[^}]*}", "")
    s = s:gsub("%s*%([%a%s]+%)%s*$", "")
    -- Strip Ctrl+Alt+C inline roll ranges attached to numbers: "142(135-154)" -> "142" and fixed "2(2)" -> "2"
    s = s:gsub("(%d+%.?%d*)%(%-?%d+%.?%d*%-%-?%d+%.?%d*%)", "%1")
    s = s:gsub("(%d+%.?%d*)%(%-?%d+%.?%d*%)", "%1")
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
    s = s:gsub("(%d+%.?%d*)%(%-?%d+%.?%d*%)", "%1")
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
        { name = "Prospero's Coin", tbl = b.data and b.data.itemMods and b.data.itemMods["Prospero's Coin"] },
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
    if t == "Prospero's Coin" then return "Prospero's Coin" end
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
                            cleanTextLines[#cleanTextLines + 1] = mlTxt
                                :gsub("(%d+%.?%d*)%(%-?%d+%.?%d*%-%-?%d+%.?%d*%)", "%1")
                                :gsub("(%d+%.?%d*)%(%-?%d+%.?%d*%)", "%1")
                        end
                        existing[#existing + 1] = {
                            kind = kind,
                            modId = matched and matched.modId or "",
                            affix = (matched and matched.mod.affix ~= "" and matched.mod.affix) or affixName,
                            text = table.concat(cleanTextLines, " / "),
                            group = (matched and matched.mod.group) or "",
                            level = matched and safe_u32(matched.mod.level) or nil,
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
                    level = matched and safe_u32(matched.mod.level) or nil,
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
        local okValid, isValid = pcall(function() return b.itemsTab:IsItemValidForSlot(item, normExplicit) end)
        if okValid and isValid == true then
            return normExplicit, false
        end
    end
    local primary = item:GetPrimarySlot()
    if primary == "Focus" then primary = "Weapon 2" end
    if primary and b.itemsTab.slots[primary] then
        return primary, false
    end
    if baseType == "Shield" or baseType == "Tower Shield" or baseType == "Crest Shield" or baseType == "Targe"
        or baseType == "Focus" or baseType == "Quiver" or baseType == "Buckler"
        or (item.base and item.base.tags and item.base.tags.shield == true) then
        if b.itemsTab.slots["Weapon 2"] then return "Weapon 2", false end
    end
    if item.base and (item.base.weapon or baseType == "Wand" or baseType == "Staff" or baseType == "Quarterstaff" or baseType == "Sceptre") then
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

local CRAFT_COARSE_WEIGHT_KEYS = {
    default = true,
    armour = true,
    weapon = true,
    one_hand_weapon = true,
    two_hand_weapon = true,
    shield = true,
    jewel = true,
    flask = true,
}

local CRAFT_SLOT_OVERRIDE_ORDER = {
    "body_armour", "helmet", "gloves", "boots", "quiver", "focus", "buckler",
    "str_shield", "dex_shield", "str_dex_shield", "str_int_shield",
    "str_dex_int_armour", "str_dex_armour", "str_int_armour", "dex_int_armour",
    "str_armour", "dex_armour", "int_armour",
    "crossbow", "bow", "wand", "staff", "warstaff", "sceptre",
    "dagger", "claw", "sword", "axe", "mace", "spear", "flail", "talisman", "trap",
    "ring", "amulet", "belt",
    "str_radius_jewel", "dex_radius_jewel", "int_radius_jewel", "radius_jewel",
    "strjewel", "dexjewel", "intjewel", "life_flask", "mana_flask", "charm",
}

local function resolve_overlay_weight(tier, weightsOverlay, effectiveTags)
    if not weightsOverlay or weightsOverlay.count <= 0 then return nil end
    local modId = tier.modId
    local ov = weightsOverlay.tagOverrides and weightsOverlay.tagOverrides[modId]
    if ov and effectiveTags then
        local matchedKey = nil
        local wk = tier._modData and tier._modData.weightKey
        if wk then
            for i = 1, #wk do
                local k = wk[i]
                if effectiveTags[k] then
                    matchedKey = k
                    local ow = ov[k]
                    if ow and ow > 0 then return ow end
                    break
                end
            end
        end
        if not matchedKey or CRAFT_COARSE_WEIGHT_KEYS[matchedKey] then
            for _, tag in ipairs(CRAFT_SLOT_OVERRIDE_ORDER) do
                if effectiveTags[tag] then
                    local ow = ov[tag]
                    if ow and ow > 0 then return ow end
                end
            end
        end
    end
    local baseW = weightsOverlay.weights and weightsOverlay.weights[modId]
    if baseW and baseW > 0 then return baseW end
    return nil
end

local function apply_pool_weights(groupsList, weightsOverlay, effectiveTags)
    local anyMatched = false
    local globalMapped = {}

    if weightsOverlay and weightsOverlay.count > 0 then
        for _, g in ipairs(groupsList) do
            for _, t in ipairs(g.tiers) do
                local w = resolve_overlay_weight(t, weightsOverlay, effectiveTags)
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
            local w = resolve_overlay_weight(t, weightsOverlay, effectiveTags)
            if w and w > 0 then
                gMapped[#gMapped + 1] = w
            end
        end
        local gMed = median_number(gMapped) or globalMed
        local gw = 0
        for _, t in ipairs(g.tiers) do
            local w = resolve_overlay_weight(t, weightsOverlay, effectiveTags)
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

local function rescale_desecrated_weights_to_normal(rawDes, normalGroups)
    local normWeights = {}
    for _, ng in ipairs(normalGroups or {}) do
        for _, nt in ipairs(ng.tiers or {}) do
            if nt.weight and nt.weight > 0 then
                normWeights[#normWeights + 1] = nt.weight
            end
        end
    end
    local normMed = median_number(normWeights)
    if normMed and normMed > 1.0 then
        for _, dg in ipairs(rawDes or {}) do
            local gw = 0
            for _, dt in ipairs(dg.tiers or {}) do
                if dt.weightEstimated and dt.weight == 1.0 then
                    dt.weight = normMed
                end
                gw = gw + (dt.weight or 0)
            end
            dg.groupWeight = gw
        end
    end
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

-- Exact 3-draw-without-group-replacement order-statistic EV over grouped tiers.
-- For k=3 (Bone Unveil): draws 3 distinct groups sequentially weighted by remaining group weights.
-- For k=6 (Omen of Abyssal Echoes): two independent 3-draw-without-replacement sets so F_6(x) = F_3(x)^2.
-- Uses O(T * G) exact incremental polynomial update for F_3(x) = 0.5*A*Q - R (zero Monte Carlo, <0.1ms).
local function eval_order_stat_ev(id, name, category, currencyItems, minLevel, tiers, kChoices)
    local filtered = {}
    local groupIdxByKey = {}
    local gW = {}
    local totalW = 0.0
    local G = 0
    for _, t in ipairs(tiers) do
        if t.level >= minLevel and t.weight > 0 then
            local gk = (t.kind or "") .. "|" .. (t.group or t.modId)
            local gi = groupIdxByKey[gk]
            if not gi then
                G = G + 1
                gi = G
                groupIdxByKey[gk] = gi
                gW[gi] = 0.0
            end
            gW[gi] = gW[gi] + t.weight
            totalW = totalW + t.weight
            filtered[#filtered + 1] = { t = t, gi = gi }
        end
    end
    if #filtered == 0 or totalW <= 0.0 or G == 0 then
        return nil
    end
    table.sort(filtered, function(a, c)
        if a.t.deltaScore ~= c.t.deltaScore then return a.t.deltaScore < c.t.deltaScore end
        return (a.t.modId or "") < (c.t.modId or "")
    end)

    local k = math.max(1, kChoices or 3)
    local drawPerSet, nSets
    if k <= 3 then
        drawPerSet = math.min(k, G)
        nSets = 1
    else
        drawPerSet = math.min(3, G)
        nSets = k / 3.0
    end

    local invW = 1.0 / totalW
    local invRem = {}
    local aArr, L, L2 = {}, {}, {}
    for u = 1, G do
        local rem1 = totalW - gW[u]
        invRem[u] = (rem1 > 1e-12) and (1.0 / rem1) or 0.0
        aArr[u] = 0.0
        L[u] = 0.0
        L2[u] = 0.0
    end

    local A, Q, R = 0.0, 0.0, 0.0
    local fSetPrev, fPowPrev = 0.0, 0.0
    local fMissSet, fMissBigSet = 0.0, 0.0
    local evD, evE, evS = 0.0, 0.0, 0.0

    local i = 1
    local nF = #filtered
    while i <= nF do
        local blkScore = filtered[i].t.deltaScore
        local blkW, blkWD, blkWE, blkWS = 0.0, 0.0, 0.0, 0.0
        local j = i
        while j <= nF and filtered[j].t.deltaScore == blkScore do
            local entry = filtered[j]
            local t = entry.t
            local u = entry.gi
            local w = t.weight
            blkW = blkW + w
            blkWD = blkWD + w * t.deltaDpsPct
            blkWE = blkWE + w * t.deltaEhpPct
            blkWS = blkWS + w * t.deltaScore

            local oldA = aArr[u]
            local newA = oldA + w
            A = A + w
            if drawPerSet == 3 then
                local dSq = newA * newA - oldA * oldA
                Q = Q + 2.0 * w * L[u]
                R = R + dSq * L[u] + w * L2[u]
                aArr[u] = newA
                local wU = gW[u]
                local invRU = invRem[u]
                for idx = 1, G do
                    if idx ~= u then
                        local rem2 = totalW - wU - gW[idx]
                        if rem2 > 1e-12 then
                            local c = invW * (invRU + invRem[idx]) / rem2
                            L[idx] = L[idx] + c * w
                            L2[idx] = L2[idx] + c * dSq
                        end
                    end
                end
            elseif drawPerSet == 2 and G >= 3 then
                Q = Q + w * L[u]
                aArr[u] = newA
                local invRU = invRem[u]
                for idx = 1, G do
                    if idx ~= u then
                        local c2 = invW * (invRU + invRem[idx])
                        L[idx] = L[idx] + c2 * w
                    end
                end
            else
                aArr[u] = newA
            end
            j = j + 1
        end

        local fSet
        if j > nF then
            fSet = 1.0
        elseif drawPerSet == 3 then
            fSet = 0.5 * A * Q - R
        elseif drawPerSet == 2 then
            if G == 2 then
                fSet = (aArr[1] / gW[1]) * (aArr[2] / gW[2])
            else
                fSet = Q
            end
        else
            fSet = A * invW
        end
        if fSet < fSetPrev then fSet = fSetPrev elseif fSet > 1.0 then fSet = 1.0 end

        local fPow = (nSets == 1) and fSet or ((nSets == 2) and (fSet * fSet) or (fSet ^ nSets))
        local pBlock = fPow - fPowPrev
        if blkW > 0.0 and pBlock > 0.0 then
            evD = evD + (blkWD / blkW) * pBlock
            evE = evE + (blkWE / blkW) * pBlock
            evS = evS + (blkWS / blkW) * pBlock
        end
        if blkScore < 1.0 then fMissSet = fSet end
        if blkScore < 3.0 then fMissBigSet = fSet end
        fSetPrev = fSet
        fPowPrev = fPow
        i = j
    end

    local missPow = (nSets == 1) and fMissSet or ((nSets == 2) and (fMissSet * fMissSet) or (fMissSet ^ nSets))
    local missBigPow = (nSets == 1) and fMissBigSet or ((nSets == 2) and (fMissBigSet * fMissBigSet) or (fMissBigSet ^ nSets))
    local hitProb = 1.0 - missPow
    local bigProb = 1.0 - missBigPow

    local rawFiltered = {}
    for idx = 1, nF do rawFiltered[idx] = filtered[idx].t end

    return {
        id = id,
        name = name,
        category = category,
        currencyItems = currencyItems,
        minLevel = minLevel,
        poolSize = nF,
        evDpsPct = round_n(evD, 2),
        evEhpPct = round_n(evE, 2),
        evScore = round_n(evS, 2),
        hitChancePct = round_n(math.max(0.0, math.min(100.0, hitProb * 100.0)), 1),
        bigHitChancePct = round_n(math.max(0.0, math.min(100.0, bigProb * 100.0)), 1),
        brickWarning = false,
        warning = nil,
        topHits = build_top_hits(rawFiltered, totalW),
    }
end

local function resolve_essence_item_key(item)
    if not item or not item.base then return nil end
    local t = item.type or item.base.type or ""
    if t == "Quarterstaff" or (t == "Staff" and item.base.subType == "Warstaff") then
        return "Warstaff"
    end
    if t == "Tower Shield" then return "TowerShield" end
    if t == "Crest Shield" then return "CrestShield" end
    if t == "Buckler" then return "Buckler" end
    if t == "Targe" then return "Targe" end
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
    if (item and item.base and item.base.weapon) or t == "Wand" or t == "Staff" or t == "Quarterstaff" or t == "Sceptre" or t == "Quiver" then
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

local function make_craft_evaluator(b, simItem, slotName, useSyntheticJewel, baseDps, baseEhp, origItemState, baseOut, baseDefM)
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
        local newDps = resolve_raw_primary_dps(out, nil)
        local dDps = (baseDps > 0.001) and compute_pct_delta(baseDps, newDps) or 0
        local dEhp = 0
        if not skipEhpUsed then
            local bM = baseDefM or extract_light_def_metrics(baseOut)
            local nM = extract_light_def_metrics(out, bM and bM.hasMoM)
            dEhp = compute_craft_ehp_pct_delta(baseOut, out, bM, nM, baseEhp)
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
                saved[#saved + 1] = { idx = idx, orig = ml.disabled }
                ml.disabled = true
            end
        end
        reset_sim_scalars()
        local okB = pcall(function() simItem:BuildModList() end)
        local out = okB and run_calc_sim(true) or nil
        for _, entry in ipairs(saved) do
            if simItem.explicitModLines[entry.idx] then
                simItem.explicitModLines[entry.idx].disabled = entry.orig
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

local function compute_essences_full(b, item, rarity, occupiedGroups, existingMods, evaluator, whittlingTarget, tClockStart, budgetSec, openPrefixes, openSuffixes)
    local out = {}
    local bestActions = {}
    if not b.data or not b.data.essences then return out, bestActions end
    if rarity ~= "MAGIC" and rarity ~= "RARE" then return out, bestActions end
    local itemKey = resolve_essence_item_key(item)
    if not itemKey then return out, bestActions end

    local openP = (openPrefixes ~= nil) and openPrefixes or 1
    local openS = (openSuffixes ~= nil) and openSuffixes or 1

    -- For Rare items, record per-removable-mod deltas across removable (non-fractured, non-bloodmarked) mods (<=6 probes)
    local fracturedGroups = {}
    local removableList = {}
    local removableCount = 0
    if rarity == "RARE" then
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
                removableCount = removableCount + 1
                removableList[removableCount] = { kind = em.kind, d = d, e = e, s = s }
            end
        end
        if removableCount == 0 then
            return out, bestActions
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
                        local blocked = (modData.group ~= nil and modData.group ~= "" and occupiedGroups[modData.group] == true)
                            or (rarity == "RARE" and (removableCount == 0 or (modData.group and fracturedGroups[modData.group])))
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

    local actionMeta = {}
    for _, cand in ipairs(candidates) do
        if (os.clock() - tClockStart) >= budgetSec then break end
        local modKind = cand.modData.type or "Explicit"
        local effRem = nil
        local sideRestricted = false
        if rarity == "RARE" then
            if modKind == "Prefix" and openP == 0 then
                sideRestricted = true
                effRem = {}
                for _, rd in ipairs(removableList) do
                    if rd.kind == "Prefix" then effRem[#effRem + 1] = rd end
                end
            elseif modKind == "Suffix" and openS == 0 then
                sideRestricted = true
                effRem = {}
                for _, rd in ipairs(removableList) do
                    if rd.kind == "Suffix" then effRem[#effRem + 1] = rd end
                end
            else
                effRem = removableList
            end
        end

        if rarity ~= "RARE" or (effRem and #effRem > 0) then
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

            local netD, netE, netS = addD, addE, addS
            local hitPct, bigHitPct = (netS >= 1.0) and 100.0 or 0.0, (netS >= 3.0) and 100.0 or 0.0
            local poolSz = 1
            local brick = false
            local warnTxt = nil
            if rarity == "RARE" and effRem and #effRem > 0 then
                local nRem = #effRem
                local sumND, sumNE, sumNS = 0.0, 0.0, 0.0
                local hitCnt, bigCnt = 0, 0
                local worstLossD, worstLossE = 0.0, 0.0
                for _, rd in ipairs(effRem) do
                    local nd = addD + rd.d
                    local ne = addE + rd.e
                    local ns = addS + rd.s
                    sumND = sumND + nd
                    sumNE = sumNE + ne
                    sumNS = sumNS + ns
                    if ns >= 1.0 then hitCnt = hitCnt + 1 end
                    if ns >= 3.0 then bigCnt = bigCnt + 1 end
                    local lD, lE = math.max(0.0, -rd.d), math.max(0.0, -rd.e)
                    if lD > worstLossD then worstLossD = lD end
                    if lE > worstLossE then worstLossE = lE end
                end
                netD = sumND / nRem
                netE = sumNE / nRem
                netS = sumNS / nRem
                hitPct = round_n((hitCnt / nRem) * 100.0, 1)
                bigHitPct = round_n((bigCnt / nRem) * 100.0, 1)
                poolSz = nRem
                brick = (worstLossD > 3.0 or worstLossE > 3.0)
                if sideRestricted then
                    warnTxt = string.format("Removes 1 random non-fractured %s (%d candidates)", modKind, nRem)
                else
                    warnTxt = string.format("Removes 1 random non-fractured modifier (%d candidates)", nRem)
                end
            end

            actionMeta[cand.ess.name] = {
                poolSize = poolSz,
                hitChancePct = hitPct,
                bigHitChancePct = bigHitPct,
                brickWarning = brick,
                warning = warnTxt,
            }
            out[#out + 1] = {
                name = cand.ess.name,
                essenceType = cand.ess.type or "",
                tierLevel = safe_u32(cand.ess.tierLevel),
                modId = cand.modId,
                modText = dispText,
                kind = modKind,
                addDpsPct = round_n(addD, 2),
                addEhpPct = round_n(addE, 2),
                evDpsPct = round_n(netD, 2),
                evEhpPct = round_n(netE, 2),
                evScore = round_n(netS, 2),
                deterministic = (rarity == "MAGIC"),
            }
        end
    end

    table.sort(out, function(a, c)
        if a.evScore ~= c.evScore then return a.evScore > c.evScore end
        return a.name < c.name
    end)

    for k = 1, math.min(2, #out) do
        local e = out[k]
        if e.evScore > 0.05 then
            local meta = actionMeta[e.name] or {}
            bestActions[#bestActions + 1] = {
                id = "essence_" .. e.name:lower():gsub("[^a-z0-9]+", "_"),
                name = e.name,
                category = "essence",
                currencyItems = { e.name },
                minLevel = e.tierLevel,
                poolSize = meta.poolSize or 1,
                evDpsPct = e.evDpsPct,
                evEhpPct = e.evEhpPct,
                evScore = e.evScore,
                hitChancePct = (meta.hitChancePct ~= nil) and meta.hitChancePct or ((e.evScore >= 1.0) and 100.0 or 0.0),
                bigHitChancePct = (meta.bigHitChancePct ~= nil) and meta.bigHitChancePct or ((e.evScore >= 3.0) and 100.0 or 0.0),
                brickWarning = meta.brickWarning == true,
                warning = meta.warning,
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
            hitChancePct = (top.deltaScore > 0.05) and 100.0 or 0.0,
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

local CRAFT_CATALYST_TAG_MAP = {
    attack = { attack = true },
    attribute = { attribute = true },
    caster = { caster = true, caster_damage = true, caster_speed = true, caster_critical = true },
    chaos = { chaos = true, chaos_damage = true, chaos_resistance = true },
    cold = { cold = true, cold_damage = true, cold_resistance = true },
    defence = { defences = true, armour = true, evasion = true, energy_shield = true },
    defences = { defences = true, armour = true, evasion = true, energy_shield = true },
    elemental = { elemental = true, elemental_damage = true, elemental_resistance = true, fire = true, cold = true, lightning = true },
    fire = { fire = true, fire_damage = true, fire_resistance = true },
    life = { life = true },
    lightning = { lightning = true, lightning_damage = true, lightning_resistance = true },
    mana = { mana = true },
    minion = { minion = true, minion_damage = true, minion_speed = true, minion_resistance = true },
    physical = { physical = true, physical_damage = true },
    resistance = { resistance = true, elemental_resistance = true, chaos_resistance = true },
    speed = { speed = true, caster_speed = true, minion_speed = true },
}

local function detect_catalyst_quality(rawText)
    if type(rawText) ~= "string" then return nil, 0 end
    local catType, pctStr = rawText:match("Quality%s*%(([^%)\r\n]+)%)%s*:%s*%+*(%d+)%%")
    if not catType then return nil, 0 end
    local q = tonumber(pctStr) or 0
    if q <= 0 then return nil, 0 end
    local lo = craft_trim(catType):lower():gsub("%s+modifiers$", ""):gsub("%s+modifier$", ""):gsub("%s+damage$", "")
    if CRAFT_CATALYST_TAG_MAP[lo] then
        return lo, q
    end
    for key in pairs(CRAFT_CATALYST_TAG_MAP) do
        if lo:find(key, 1, true) then
            return key, q
        end
    end
    return nil, 0
end

local function append_phase0_craft_actions(ctx)
    local existingMods = ctx.existingMods
    local normalGroups = ctx.normalGroups
    local normalBudgetCapped = ctx.normalBudgetCapped
    local openPrefixes = ctx.openPrefixes
    local openSuffixes = ctx.openSuffixes
    local evaluator = ctx.evaluator
    local whittlingTarget = ctx.whittlingTarget
    local remCache = (whittlingTarget and whittlingTarget._remByMod) or {}
    local push_action = ctx.pushAction

    local function get_rem_delta(em)
        local c = remCache[em]
        if c then return c.d, c.e, c.s end
        if not em.simLineIndices or #em.simLineIndices == 0 then
            return 0, 0, 0
        end
        local d, e, s = evaluator.evalDisabled(em.simLineIndices)
        remCache[em] = { d = d, e = e, s = s }
        return d, e, s
    end

    local remPrefixes, remSuffixes, remDesecrated = {}, {}, {}
    for _, em in ipairs(existingMods or {}) do
        if not em.fractured and not em.bloodmarked and em.simLineIndices and #em.simLineIndices > 0 then
            if em.kind == "Prefix" then remPrefixes[#remPrefixes + 1] = em
            elseif em.kind == "Suffix" then remSuffixes[#remSuffixes + 1] = em end
            if em.desecrated then remDesecrated[#remDesecrated + 1] = em end
        end
    end

    -- 1. Omen of Sinistral / Dextral Erasure + Chaos Orb (Normal / Greater / Perfect)
    local function eval_directional_erasure(id, name, currencyItems, minLevel, cands, targetKind)
        if not cands or #cands == 0 then return nil end
        local nValid = 0
        local sumEvD, sumEvE, sumEvS, sumHitP, sumBigP = 0.0, 0.0, 0.0, 0.0, 0.0
        local unionTiers, unionWeight, poolMax = {}, 0.0, 0
        local worstLossD, worstLossE, worstMod = 0.0, 0.0, nil

        for _, em in ipairs(cands) do
            local remD, remE, remS = get_rem_delta(em)
            local lossD, lossE = math.max(0, -remD), math.max(0, -remE)
            if (lossD + lossE) > (worstLossD + worstLossE) then
                worstLossD, worstLossE, worstMod = lossD, lossE, em
            end
            local cOpenP = openPrefixes + ((targetKind == "Prefix") and 1 or 0)
            local cOpenS = openSuffixes + ((targetKind == "Suffix") and 1 or 0)
            local bTiers, bTotW = {}, 0.0
            for _, grp in ipairs(normalGroups) do
                -- Include unevaluated groups' weights inside bTotW (with 0 delta conservative bound)
                local kindOk = (grp.kind == "Prefix" and cOpenP > 0) or (grp.kind == "Suffix" and cOpenS > 0)
                local grpOk = (not grp.whittleOnly) or (grp.group == em.group)
                if kindOk and grpOk then
                    for _, t in ipairs(grp.tiers) do
                        if t.level >= minLevel and t.weight > 0 then
                            bTiers[#bTiers + 1] = t
                            bTotW = bTotW + t.weight
                        end
                    end
                end
            end
            if #bTiers > 0 and bTotW > 0 then
                local bD, bE, bS, bHitW, bBigW = 0.0, 0.0, 0.0, 0.0, 0.0
                for _, t in ipairs(bTiers) do
                    local w = t.weight
                    local d = t.deltaDpsPct + remD
                    local e = t.deltaEhpPct + remE
                    local s = t.deltaScore + remS
                    bD = bD + w * d; bE = bE + w * e; bS = bS + w * s
                    if s >= 1.0 then bHitW = bHitW + w end
                    if s >= 3.0 then bBigW = bBigW + w end
                    unionTiers[#unionTiers + 1] = {
                        group = t.group, modId = t.modId, kind = t.kind, text = t.text,
                        level = t.level, deltaDpsPct = d, deltaEhpPct = e, deltaScore = s,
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
        local brick = (worstLossD > 3.0) or (worstLossE > 3.0)
        local warnTxt = nil
        if brick and worstMod then
            warnTxt = string.format(
                "1-in-%d risk of erasing '%s' (-%.1f%% DPS / -%.1f%% eHP)",
                #cands, worstMod.text, worstLossD, worstLossE
            )
        end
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
            brickWarning = brick,
            warning = warnTxt,
            topHits = build_top_hits(unionTiers, unionWeight),
        }
    end

    if #remPrefixes > 0 then
        push_action(eval_directional_erasure("sinistral_erasure_chaos", "Sinistral Erasure + Chaos (Prefix)", { "Omen of Sinistral Erasure", "Chaos Orb" }, 1, remPrefixes, "Prefix"))
        if ctx.mode == "full" then
            push_action(eval_directional_erasure("sinistral_erasure_greater_chaos", "Sinistral Erasure + Greater Chaos (35+)", { "Omen of Sinistral Erasure", "Greater Chaos Orb" }, 35, remPrefixes, "Prefix"))
        end
    end
    if #remSuffixes > 0 then
        push_action(eval_directional_erasure("dextral_erasure_chaos", "Dextral Erasure + Chaos (Suffix)", { "Omen of Dextral Erasure", "Chaos Orb" }, 1, remSuffixes, "Suffix"))
        if ctx.mode == "full" then
            push_action(eval_directional_erasure("dextral_erasure_greater_chaos", "Dextral Erasure + Greater Chaos (35+)", { "Omen of Dextral Erasure", "Greater Chaos Orb" }, 35, remSuffixes, "Suffix"))
        end
    end

    -- 2. Omen of Light + Orb of Annulment (cleanses Desecrated mod ONLY, zero risk to normal mods!)
    if #remDesecrated > 0 then
        local sumD, sumE, sumS, worstD, worstE = 0.0, 0.0, 0.0, 0.0, 0.0
        for _, em in ipairs(remDesecrated) do
            local d, e, s = get_rem_delta(em)
            sumD = sumD + d; sumE = sumE + e; sumS = sumS + s
            if math.max(0, -d) > worstD then worstD = math.max(0, -d) end
            if math.max(0, -e) > worstE then worstE = math.max(0, -e) end
        end
        local nD = #remDesecrated
        local brick = (worstD > 3.0) or (worstE > 3.0)
        push_action({
            id = "omen_of_light_annul",
            name = "Omen of Light + Annul (Strip Desecrated)",
            category = "annul",
            currencyItems = { "Omen of Light", "Orb of Annulment" },
            minLevel = 1,
            poolSize = nD,
            evDpsPct = round_n(sumD / nD, 2),
            evEhpPct = round_n(sumE / nD, 2),
            evScore = round_n(sumS / nD, 2),
            hitChancePct = 0.0,
            bigHitChancePct = 0.0,
            brickWarning = brick,
            warning = brick
                and string.format("Removes Desecrated '%s' (-%.1f%% DPS / -%.1f%% eHP)", remDesecrated[1].text, worstD, worstE)
                or string.format("Safely strips Desecrated '%s' without risking normal affixes", remDesecrated[1].text),
            topHits = {},
        })
    end

    -- 3. Targeted Annulment (Sinistral / Dextral) in full mode for Craft Lab planning
    if ctx.mode == "full" then
        local function push_dir_annul(id, name, currencies, cands, labelSide)
            if #cands == 0 then return end
            local sumD, sumE, sumS, worstD, worstE, worstMod = 0.0, 0.0, 0.0, 0.0, 0.0, nil
            local safeCnt = 0
            for _, em in ipairs(cands) do
                local d, e, s = get_rem_delta(em)
                sumD = sumD + d; sumE = sumE + e; sumS = sumS + s
                local lD, lE = math.max(0, -d), math.max(0, -e)
                if lD < 1.0 and lE < 1.0 then safeCnt = safeCnt + 1 end
                if (lD + lE) > (worstD + worstE) then
                    worstD, worstE, worstMod = lD, lE, em
                end
            end
            local nC = #cands
            local brick = (worstD > 3.0) or (worstE > 3.0)
            push_action({
                id = id,
                name = name,
                category = "annul",
                currencyItems = currencies,
                minLevel = 1,
                poolSize = nC,
                evDpsPct = round_n(sumD / nC, 2),
                evEhpPct = round_n(sumE / nC, 2),
                evScore = round_n(sumS / nC, 2),
                hitChancePct = round_n((safeCnt / nC) * 100.0, 1),
                bigHitChancePct = 0.0,
                brickWarning = brick,
                warning = brick and worstMod
                    and string.format("1-in-%d risk of annulling %s '%s' (-%.1f%% DPS / -%.1f%% eHP)", nC, labelSide, worstMod.text, worstD, worstE)
                    or string.format("Opens 1 %s slot (%d/%d removable mods are low-impact)", labelSide, safeCnt, nC),
                topHits = {},
            })
        end
        push_dir_annul("sinistral_annul", "Sinistral Annulment (Remove Prefix)", { "Omen of Sinistral Annulment", "Orb of Annulment" }, remPrefixes, "Prefix")
        push_dir_annul("dextral_annul", "Dextral Annulment (Remove Suffix)", { "Omen of Dextral Annulment", "Orb of Annulment" }, remSuffixes, "Suffix")
    end

    -- 4. Omen of Catalysing Exaltation + Exalted Orb (when item carries Catalyst quality)
    local catType, catQual = detect_catalyst_quality(ctx.rawText)
    if catType and catQual > 0 and (openPrefixes + openSuffixes) >= 1 and ctx.exaltTiers and #ctx.exaltTiers > 0 then
        local tagSet = CRAFT_CATALYST_TAG_MAP[catType]
        local mult = 1.0 + 9.0 * math.min(2.5, catQual / 20.0)
        local boosted = {}
        local matchedAny = false
        for _, t in ipairs(ctx.exaltTiers) do
            local isMatch = false
            local tTags = (t._modData and t._modData.modTags) or t.modTags or {}
            for _, mt in ipairs(tTags) do
                if tagSet[mt] then isMatch = true; break end
            end
            if isMatch then matchedAny = true end
            boosted[#boosted + 1] = {
                group = t.group,
                modId = t.modId,
                kind = t.kind,
                text = t.text,
                level = t.level,
                deltaDpsPct = t.deltaDpsPct,
                deltaEhpPct = t.deltaEhpPct,
                deltaScore = t.deltaScore,
                weight = isMatch and (t.weight * mult) or t.weight,
            }
        end
        if matchedAny then
            local prettyCat = catType:sub(1, 1):upper() .. catType:sub(2)
            push_action(eval_single_draw_ev(
                "catalysing_exalt",
                string.format("Catalysing Exaltation (%s %d%%)", prettyCat, catQual),
                "omen_exalt",
                { "Omen of Catalysing Exaltation", "Exalted Orb" },
                1,
                boosted
            ))
        end
    end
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
    for ln in rawText:gmatch("[^\r\n]+") do
        if ln:match("^%s*(.-)%s*$") == "Unidentified" then
            return { ok = false, craftable = false, error = "Item is Unidentified — identify it in-game before analyzing craft odds" }
        end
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

    -- Determine dynamic max Prefixes / Suffixes (honoring Dusk/Gloam/Penumbra/Tenebrous Rings, +1P/+1S mods, etc.)
    local isFlaskOrCharm = (baseType == "Flask" or baseType == "Charm")
    local isJewel = (baseType == "Jewel")
    local maxPrefixes, maxSuffixes = compute_dynamic_affix_limits(item, baseType, rarity)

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
    elseif baseType == "Transcendent Limb" then
        craftable = false
        lockReason = "Transcendent Limb — limb prosthetics cannot be modified or corrupted"
    elseif baseType == "Prospero's Coin" then
        craftable = false
        lockReason = "Prospero's Coin — Assassin coins cannot be modified with standard currency orbs"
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
    local baseDps = resolve_raw_primary_dps(baseOut, baseM)
    local baseEhp = safe_max_hit(baseOut.TotalEHP)
    local baseDefM = extract_light_def_metrics(baseOut, baseM.hasMoM)

    local bossRepSlot, shouldEvalBoss = nil, false
    if slotName then
        bossRepSlot, shouldEvalBoss = resolve_boss_rep_slot(b, slotName, ARC_BRIDGE.state.bossSkillIndex)
    end
    local evaluator = make_craft_evaluator(b, simItem, slotName, useSyntheticJewel, baseDps, baseEhp, origItemState, baseOut, baseDefM)

    -- Serialize clean existingMods output
    local existingModsOut = {}
    for _, em in ipairs(existingMods) do
        existingModsOut[#existingModsOut + 1] = {
            kind = em.kind,
            modId = em.modId,
            affix = em.affix,
            text = em.text,
            group = em.group,
            level = em.level or 0,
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
        if corrupted or sanctified or mirrored or isFlaskOrCharm or baseType == "Transcendent Limb" or baseType == "Prospero's Coin" then
            return {}
        end
        local cGroups = collect_pool_groups(item, b.data.itemMods.Corruption, "corrupted", effectiveTags, {}, 999, nil, existingModTagsSet, nil)
        apply_pool_weights(cGroups, weightsOverlay, effectiveTags)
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
            whittlingUncertain = false,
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
    local whittlingUncertain = false
    if rarity == "RARE" then
        local minLvl = 1e9
        local tied = {}
        for _, em in ipairs(existingMods) do
            if not em.fractured and not em.bloodmarked then
                if em.level == nil or em.kind == "Unknown" then
                    whittlingUncertain = true
                else
                    local ml = safe_u32(em.level)
                    if ml < minLvl then
                        minLvl = ml
                        tied = { em }
                    elseif ml == minLvl then
                        tied[#tied + 1] = em
                    end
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
            local worstLossD, worstLossE, worstCombLoss, worstMod = 0.0, 0.0, -1.0, tied[1]
            for _, tm in ipairs(tied) do
                local d, e, s = evaluator.evalDisabled(tm.simLineIndices)
                remDSum = remDSum + d
                remESum = remESum + e
                remSSum = remSSum + s
                evalCnt = evalCnt + 1
                if tm.group and tm.group ~= "" then whittleGroupsSet[tm.group] = true end
                if tm.kind and tm.kind ~= "" then whittleKindsSet[tm.kind] = true end
                remByMod[tm] = { d = d, e = e, s = s }
                local lD = math.max(0.0, -d)
                local lE = math.max(0.0, -e)
                if lD > worstLossD then worstLossD = lD end
                if lE > worstLossE then worstLossE = lE end
                if (lD + lE) > worstCombLoss then
                    worstCombLoss = lD + lE
                    worstMod = tm
                end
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
            local brick = (worstLossD > 3.0) or (worstLossE > 3.0)
            local primaryT = brick and worstMod or tied[1]
            local brickReason = nil
            if brick then
                local wRec = remByMod[primaryT]
                local wD = (wRec and math.max(0.0, -wRec.d) or worstLossD) + 0.0
                local wE = (wRec and math.max(0.0, -wRec.e) or worstLossE) + 0.0
                if #tied > 1 then
                    brickReason = string.format("1-in-%d risk of erasing '%s' (-%.1f%% DPS / -%.1f%% eHP) (tied across %d lowest-level mods)", #tied, primaryT.text, wD, wE, #tied)
                else
                    brickReason = string.format("Erasing '%s' loses %.1f%% DPS / %.1f%% eHP", primaryT.text, wD, wE)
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
                level = primaryT.level or 0,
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

    -- Stage 1: Build normal rollable groups (Respecting open P/S, Regal expansion, Whittling, & Sinistral/Dextral Erasure!)
    local postWhittleOpenP = openPrefixes + ((whittlingTarget and whittlingTarget.kindsSet and whittlingTarget.kindsSet["Prefix"]) and 1 or 0)
    local postWhittleOpenS = openSuffixes + ((whittlingTarget and whittlingTarget.kindsSet and whittlingTarget.kindsSet["Suffix"]) and 1 or 0)
    local canRegal = (rarity == "MAGIC" and not isFlaskOrCharm)
    local erasureCtx = { openP = openPrefixes, openS = openSuffixes, groupsSet = nil }
    do
        local gSet = nil
        if whittlingTarget and whittlingTarget.groupsSet then
            gSet = {}
            for gk in pairs(whittlingTarget.groupsSet) do gSet[gk] = true end
        end
        if rarity == "RARE" then
            local hasRemP, hasRemS = false, false
            for _, em in ipairs(existingMods or {}) do
                if not em.fractured and not em.bloodmarked and em.simLineIndices and #em.simLineIndices > 0 then
                    if em.kind == "Prefix" then hasRemP = true
                    elseif em.kind == "Suffix" then hasRemS = true end
                    if em.group and em.group ~= "" then
                        gSet = gSet or {}
                        gSet[em.group] = true
                    end
                end
            end
            if hasRemP then erasureCtx.openP = openPrefixes + 1 end
            if hasRemS then erasureCtx.openS = openSuffixes + 1 end
        end
        erasureCtx.groupsSet = gSet
    end

    local rawNormalGroups = collect_pool_groups(
        item,
        item.affixes,
        "normal",
        effectiveTags,
        occupiedGroups,
        effectiveIlvl,
        erasureCtx.groupsSet,
        existingModTagsSet,
        nil
    )

    local normalGroups = {}
    for _, grp in ipairs(rawNormalGroups) do
        local canExalt = (not grp.whittleOnly) and (
            (grp.kind == "Prefix" and openPrefixes > 0)
            or (grp.kind == "Suffix" and openSuffixes > 0)
        )
        local inWhittleGrp = (not grp.whittleOnly)
            or (whittlingTarget ~= nil and whittlingTarget.groupsSet ~= nil and whittlingTarget.groupsSet[grp.group] == true)
        local canWhittle = (whittlingTarget ~= nil) and inWhittleGrp and (
            (grp.kind == "Prefix" and postWhittleOpenP > 0)
            or (grp.kind == "Suffix" and postWhittleOpenS > 0)
        )
        local canUseRegal = canRegal and (not grp.whittleOnly)
        local canErasure = (rarity == "RARE") and (
            (grp.kind == "Prefix" and erasureCtx.openP > 0)
            or (grp.kind == "Suffix" and erasureCtx.openS > 0)
        )
        if canExalt or canWhittle or canUseRegal or canErasure then
            grp.canExalt = canExalt
            grp.canWhittle = canWhittle
            grp.canRegal = canUseRegal
            grp.canErasure = canErasure
            grp._prio = group_priority_score(grp) + ((canExalt or canWhittle or canUseRegal) and 1000 or 0)
            normalGroups[#normalGroups + 1] = grp
        end
    end

    table.sort(normalGroups, function(a, c)
        if a._prio ~= c._prio then return a._prio > c._prio end
        return a.group < c.group
    end)

    local normalWeightMode = apply_pool_weights(normalGroups, weightsOverlay, effectiveTags)
    local weightMode = normalWeightMode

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
    local lordRawCount = { Amanamu = 0, Ulaman = 0, Kurgal = 0 }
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
        local dm = apply_pool_weights(rawDes, weightsOverlay, effectiveTags)
        if dm == "weighted" then
            weightMode = "weighted"
        elseif normalWeightMode == "weighted" then
            rescale_desecrated_weights_to_normal(rawDes, normalGroups)
        end
        table.sort(rawDes, function(a, c)
            local pa, pc = group_priority_score(a), group_priority_score(c)
            if pa ~= pc then return pa > pc end
            return a.group < c.group
        end)
        for _, grp in ipairs(rawDes) do
            if grp.lordTag and lordRawCount[grp.lordTag] ~= nil then
                lordRawCount[grp.lordTag] = lordRawCount[grp.lordTag] + 1
            end
        end
        -- Promote up to 3 groups per present Lord tag so Lord Omens (Liege/Sovereign/Blackblooded) never truncate to 1 group!
        local desEvalOrder = {}
        local pickedDes = {}
        for _ = 1, 3 do
            for _, lordName in ipairs({ "Amanamu", "Ulaman", "Kurgal" }) do
                for idxR, grp in ipairs(rawDes) do
                    if not pickedDes[idxR] and grp.lordTag == lordName then
                        desEvalOrder[#desEvalOrder + 1] = grp
                        pickedDes[idxR] = true
                        break
                    end
                end
            end
        end
        for idxR, grp in ipairs(rawDes) do
            if not pickedDes[idxR] then
                desEvalOrder[#desEvalOrder + 1] = grp
            end
        end
        local lordPromoted = math.min(3, lordRawCount.Amanamu)
            + math.min(3, lordRawCount.Ulaman)
            + math.min(3, lordRawCount.Kurgal)
        local tDesStart = os.clock()
        local desBudgetSec = (mode == "full") and 0.075 or 0.050
        local maxDesEval = (mode == "full")
            and math.min(math.max(12, lordPromoted), #desEvalOrder)
            or math.min(math.max(9, lordPromoted), #desEvalOrder)
        local minDesGuaranteed = math.min(math.max(4, lordPromoted), #desEvalOrder)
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
        -- Always include unevaluated groups' weights inside totalW (with conservative 0 delta)
        -- so budget-capping never truncates low-priority filler mods from the denominator!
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
                if grp.canWhittle then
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

        -- 3b. Phase 0 PoE 2 1.0.1.1 Actions: Sinistral/Dextral Erasure, Omen of Light, Targeted Annul, Catalysing Exalt
        if not isFlaskOrCharm then
            append_phase0_craft_actions({
                mode = mode,
                rawText = rawText,
                existingMods = existingMods,
                normalGroups = normalGroups,
                normalBudgetCapped = normalBudgetCapped,
                openPrefixes = openPrefixes,
                openSuffixes = openSuffixes,
                evaluator = evaluator,
                whittlingTarget = whittlingTarget,
                exaltTiers = exaltTiers,
                pushAction = push_action,
            })
        end

        -- 4. Abyssal Bone Desecration (Exact 1-of-3 & 1-of-6 Order-Statistic EV!)
        if canDesecrate then
            local preservedBone, ancientBone, gnawedBone = select_bone_names(item)
            local bonePool = {}
            local allowP = (hasUnrevealedDesecrated and unrevP > 0) or (not hasUnrevealedDesecrated and openPrefixes > 0)
            local allowS = (hasUnrevealedDesecrated and unrevS > 0) or (not hasUnrevealedDesecrated and openSuffixes > 0)
            for _, grp in ipairs(normalGroups) do
                if (not grp.whittleOnly) and ((grp.kind == "Prefix" and allowP) or (grp.kind == "Suffix" and allowS)) then
                    for _, t in ipairs(grp.tiers) do bonePool[#bonePool + 1] = t end
                end
            end
            local amanamuPool, ulamanPool, kurgalPool = {}, {}, {}
            local lordEvalCount = { Amanamu = 0, Ulaman = 0, Kurgal = 0 }
            for _, grp in ipairs(desecratedGroups) do
                if grp._evaluated and grp.lordTag and lordEvalCount[grp.lordTag] ~= nil then
                    lordEvalCount[grp.lordTag] = lordEvalCount[grp.lordTag] + 1
                end
                for _, t in ipairs(grp.tiers) do
                    bonePool[#bonePool + 1] = t
                    if grp.lordTag == "Amanamu" then amanamuPool[#amanamuPool + 1] = t
                    elseif grp.lordTag == "Ulaman" then ulamanPool[#ulamanPool + 1] = t
                    elseif grp.lordTag == "Kurgal" then kurgalPool[#kurgalPool + 1] = t end
                end
            end
            local boneLabel = (gnawedBone and itemLevel > 0 and itemLevel <= 64) and gnawedBone or preservedBone
            push_action(eval_order_stat_ev("preserved_bone", boneLabel .. " (1-of-3 Unveil)", "desecrate", { boneLabel }, 1, bonePool, 3))
            if ancientBone then
                push_action(eval_order_stat_ev("ancient_bone", ancientBone .. " (1-of-3, 40+)", "desecrate", { ancientBone }, 40, bonePool, 3))
            end
            push_action(eval_order_stat_ev("abyssal_echoes", "Abyssal Echoes + " .. boneLabel .. " (1-of-6)", "desecrate", { "Omen of Abyssal Echoes", boneLabel }, 1, bonePool, 6))
            if #amanamuPool > 0 and lordEvalCount.Amanamu >= math.min(3, lordRawCount.Amanamu) then
                push_action(eval_order_stat_ev("omen_liege", "Omen of the Liege (Amanamu)", "desecrate", { "Omen of the Liege", boneLabel }, 1, amanamuPool, 3))
            end
            if #ulamanPool > 0 and lordEvalCount.Ulaman >= math.min(3, lordRawCount.Ulaman) then
                push_action(eval_order_stat_ev("omen_sovereign", "Omen of the Sovereign (Ulaman)", "desecrate", { "Omen of the Sovereign", boneLabel }, 1, ulamanPool, 3))
            end
            if #kurgalPool > 0 and lordEvalCount.Kurgal >= math.min(3, lordRawCount.Kurgal) then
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
            local essList, essActs = compute_essences_full(b, item, rarity, occupiedGroups, existingMods, evaluator, whittlingTarget, tClockStart, essBudget, openPrefixes, openSuffixes)
            essencesOut = essList
            for _, act in ipairs(essActs) do push_action(act) end
        end

        -- Bloodvials (ModBloodmarked.lua — only 3-9 suffixes per base, always evaluate cleanly!)
        if rarity == "RARE" and openSuffixes >= 1 and not hasBloodmarked and not isJewel and not isFlaskOrCharm and b.data.itemMods and b.data.itemMods.Bloodmarked then
            bloodmarkedGroups = collect_pool_groups(item, b.data.itemMods.Bloodmarked, "bloodmarked", effectiveTags, occupiedGroups, effectiveIlvl, nil, existingModTagsSet, nil)
            apply_pool_weights(bloodmarkedGroups, weightsOverlay, effectiveTags)
            local bvBudget = math.max(budgetSec, (os.clock() - tClockStart) + 0.028)
            local byVial = {}
            for _, grp in ipairs(bloodmarkedGroups) do
                if (os.clock() - tClockStart) < bvBudget then
                    evaluate_group_tiers(grp, evaluator, baseM, tClockStart, bvBudget)
                    evaluatedGroupsCount = evaluatedGroupsCount + 1
                else
                    budgetCapped = true
                end
                if grp._evaluated then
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
        elseif (not g.whittleOnly) and (g.canExalt or g.canRegal or g.canWhittle) then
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
        whittlingUncertain = whittlingUncertain,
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
    for ln in rawText:gmatch("[^\r\n]+") do
        if ln:match("^%s*(.-)%s*$") == "Unidentified" then
            return { ok = false, error = "Item is Unidentified — identify it in-game before previewing craft mods" }
        end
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
            or (b.data.itemMods["Prospero's Coin"] and b.data.itemMods["Prospero's Coin"][modId])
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
    local baseDps = resolve_raw_primary_dps(baseOut, baseM)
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
            local cDps = resolve_raw_primary_dps(cOut, cM)
            local dD = (baseDps > 0.001) and compute_pct_delta(baseDps, cDps) or 0
            local dE = compute_craft_ehp_pct_delta(baseOut, cOut, baseM, cM, baseEhp)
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
    local newDps = resolve_raw_primary_dps(newOut, newM)
    local newEhp = safe_max_hit((newOut and newOut.TotalEHP) or newM.totalEhp)
    local deltaDpsPct = (baseDps > 0.001) and compute_pct_delta(baseDps, newDps) or 0
    local deltaEhpPct = compute_craft_ehp_pct_delta(baseOut, newOut, baseM, newM, baseEhp)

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

-- Export shared craft helpers on internal bridge table B for bridge/craft_catalog.lua
B.load_craft_weights_overlay = load_craft_weights_overlay
B.resolve_overlay_weight = resolve_overlay_weight
B.apply_pool_weights = apply_pool_weights
B.rescale_desecrated_weights_to_normal = rescale_desecrated_weights_to_normal
B.resolve_existing_affixes = resolve_existing_affixes
B.compute_dynamic_affix_limits = compute_dynamic_affix_limits
B.resolve_essence_item_key = resolve_essence_item_key
B.expand_essence_placeholder = expand_essence_placeholder
B.extract_mod_ranges = extract_mod_ranges
B.extract_line_numbers = extract_line_numbers
B.detect_catalyst_quality = detect_catalyst_quality
B.select_bone_names = select_bone_names
B.resolve_craft_slot = resolve_craft_slot
B.get_parsed_craft_mod = get_parsed_craft_mod
B.make_craft_evaluator = make_craft_evaluator
B.evaluate_group_tiers = evaluate_group_tiers
B.collect_pool_groups = collect_pool_groups
B.resolve_raw_primary_dps = resolve_raw_primary_dps
B.extract_light_def_metrics = extract_light_def_metrics
B.primary_affix_table_name = primary_affix_table_name
B.mod_text_display = mod_text_display
B.CRAFT_BLOODVIAL_BY_TAG = CRAFT_BLOODVIAL_BY_TAG
B.CRAFT_LORD_BY_TAG = CRAFT_LORD_BY_TAG
B.CRAFT_NON_HOMOG_TAGS = CRAFT_NON_HOMOG_TAGS
