-- Omen v7.3 - Embedded PoB2 Lua Bridge: PoB XML & GGG Character JSON Import/Export
local B = ... or (ARC_BRIDGE and ARC_BRIDGE._internal) or {}

local opt_str = B.opt_str
local opt_num = B.opt_num
local safe_u32 = B.safe_u32
local extract_output_metrics = B.extract_output_metrics
local effective_primary_dps = B.effective_primary_dps
local refresh_warm_calculators = B.refresh_warm_calculators
local auto_detect_boss_skill_index = B.auto_detect_boss_skill_index
local truncate_utf8_bytes = B.truncate_utf8_bytes
local extract_xml_config_keys = B.extract_xml_config_keys
local extract_imported_config_inputs = B.extract_imported_config_inputs
local serialize_gem_obj = B.serialize_gem_obj
local extract_custom_mods = B.extract_custom_mods
local is_exportable_tree_node = B.is_exportable_tree_node
local get_switchable_alt_id_map = B.get_switchable_alt_id_map
local lookup_gem_by_game_id = B.lookup_gem_by_game_id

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
    local clearIdxXml = b.mainSocketGroup or 1
    local bossIdxXml = auto_detect_boss_skill_index(b, clearIdxXml)
    ARC_BRIDGE.state.clearSkillIndex = clearIdxXml
    ARC_BRIDGE.state.bossSkillIndex = bossIdxXml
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
                if node.allocMode == 1 or node.allocMode == 2 or node.allocMode == 3 then
                    passiveWeaponSets[tostring(nid)] = node.allocMode
                end
            elseif node.isQuestReward or (node.isFreeAllocate and not (node.ascendancyName and node.ascendancyName ~= "")) then
                questRewardNodeIds[#questRewardNodeIds + 1] = nid
            end
        end
    end
    table.sort(nodeIds)
    table.sort(questRewardNodeIds)

    -- Deduplicate legacy customMods lines (e.g. "Omen Quests & Custom" round-tripped through PoB2 Desktop)
    -- that duplicate stats already granted natively by allocated PoE 2 1.0 questRewardNodes!
    if #questRewardNodeIds > 0 and b.configTab then
        local coveredQuestStats = {}
        for _, qnid in ipairs(questRewardNodeIds) do
            local qnode = b.spec.allocNodes and b.spec.allocNodes[qnid]
            if type(qnode) == "table" and type(qnode.sd) == "table" then
                for _, sline in ipairs(qnode.sd) do
                    if type(sline) == "string" then
                        local lo = (sline:match("^%s*(.-)%s*$") or ""):lower()
                        if lo ~= "" then
                            coveredQuestStats[lo] = (coveredQuestStats[lo] or 0) + 1
                        end
                    end
                end
            end
        end
        if next(coveredQuestStats) ~= nil then
            local strippedAny = false
            local function strip_covered_text(txt)
                if type(txt) ~= "string" or txt == "" then return txt end
                local kept = {}
                local changed = false
                for line in txt:gmatch("[^\r\n]+") do
                    local trimmed = line:match("^%s*(.-)%s*$") or ""
                    local lo = trimmed:lower()
                    if lo ~= "" and coveredQuestStats[lo] and coveredQuestStats[lo] > 0 then
                        coveredQuestStats[lo] = coveredQuestStats[lo] - 1
                        changed = true
                    elseif trimmed ~= "" then
                        kept[#kept + 1] = trimmed
                    end
                end
                if changed then
                    strippedAny = true
                    return table.concat(kept, "\n")
                end
                return txt
            end
            local activeCfgSet = b.configTab.configSets and b.configTab.configSets[b.configTab.activeConfigSetId]
            if activeCfgSet and type(activeCfgSet.customModsList) == "table" then
                local newBlocks = {}
                for _, blk in ipairs(activeCfgSet.customModsList) do
                    if blk.enabled ~= false and type(blk.text) == "string" and blk.text ~= "" then
                        local cleaned = strip_covered_text(blk.text)
                        if cleaned ~= "" then
                            blk.text = cleaned
                            newBlocks[#newBlocks + 1] = blk
                        end
                    else
                        newBlocks[#newBlocks + 1] = blk
                    end
                end
                if strippedAny then
                    activeCfgSet.customModsList = newBlocks
                end
            end
            if b.configTab.input and type(b.configTab.input.customMods) == "string" and b.configTab.input.customMods ~= "" then
                local cleaned = strip_covered_text(b.configTab.input.customMods)
                b.configTab.input.customMods = (cleaned ~= "") and cleaned or nil
            end
            if strippedAny then
                if b.configTab.UpdateControls then
                    pcall(function() b.configTab:UpdateControls() end)
                end
                if b.configTab.BuildModList then
                    b.configTab:BuildModList()
                end
                refresh_warm_calculators()
            end
        end
    end

    -- Extract Str/Dex/Int attribute node overrides + multiple-choice quest/ascendancy variant overrides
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
    if type(b.spec.variantOverrides) == "table" then
        for nid, ov in pairs(b.spec.variantOverrides) do
            local k = tostring(nid)
            if not variantOverrides[k] then
                local effId = type(ov) == "table" and opt_num(ov.variantEffectId or ov.effectId) or opt_num(ov)
                if effId and effId > 0 then
                    variantOverrides[k] = math.floor(effId)
                end
            end
        end
    end
    if not convertedFrom and type(rootNode) == "table" then
        for _, child in ipairs(rootNode) do
            if type(child) == "table" and child.elem == "Tree" then
                local specsXml = {}
                for _, sp in ipairs(child) do
                    if type(sp) == "table" and sp.elem == "Spec" then
                        specsXml[#specsXml + 1] = sp
                    end
                end
                local aIdx = math.max(1, math.min(#specsXml, tonumber(child.attrib and child.attrib.activeSpec) or 1))
                local aSpec = specsXml[aIdx]
                if type(aSpec) == "table" then
                    for _, spCh in ipairs(aSpec) do
                        if type(spCh) == "table" and spCh.elem == "Overrides" then
                            for _, ovEl in ipairs(spCh) do
                                if type(ovEl) == "table" and ovEl.elem == "VariantOverride" and type(ovEl.attrib) == "table" then
                                    local nid = opt_num(ovEl.attrib.nodeId)
                                    local effId = opt_num(ovEl.attrib.effectId)
                                    if nid and effId and effId > 0 then
                                        local k = tostring(math.floor(nid))
                                        if not variantOverrides[k] then
                                            variantOverrides[k] = math.floor(effId)
                                        end
                                    end
                                end
                            end
                        end
                    end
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
        if not sg.source and not sg.sourceItem and not sg.sourceNode then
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
                isBoss = (bossIdxXml ~= nil and idx == bossIdxXml),
                includeInFullDPS = (sg.includeInFullDPS == true),
                weaponSet = wSet,
                gems = gems,
            }
        end
    end

    -- v7.3: Extract imported <Config> scalar combat inputs & customMods (from customModsList and/or input.customMods)
    local importedConfigInputs = extract_imported_config_inputs(b, explicitXmlConfigKeys)
    ARC_BRIDGE.state.importedConfigInputs = next(importedConfigInputs) and importedConfigInputs or nil
    ARC_BRIDGE.state.autoResistancePenalty = false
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
                if node.allocMode == 1 or node.allocMode == 2 or node.allocMode == 3 then
                    spWs[tostring(nid)] = node.allocMode
                end
            end
        end
        table.sort(spNodeIds)

        local spAttr = {}
        local spVariant = {}
        for nid, ov in pairs(sp.hashOverrides or {}) do
            if type(ov) == "table" then
                if ov.isAttribute and ov.dn then
                    spAttr[tostring(nid)] = tostring(ov.dn)
                elseif ov.isMultipleChoiceVariant and ov.variantEffectId then
                    local effId = opt_num(ov.variantEffectId)
                    if effId and effId > 0 then
                        spVariant[tostring(nid)] = math.floor(effId)
                    end
                end
            end
        end
        if type(sp.variantOverrides) == "table" then
            for nid, ov in pairs(sp.variantOverrides) do
                local k = tostring(nid)
                if not spVariant[k] then
                    local effId = type(ov) == "table" and opt_num(ov.variantEffectId or ov.effectId) or opt_num(ov)
                    if effId and effId > 0 then
                        spVariant[k] = math.floor(effId)
                    end
                end
            end
        end
        if not convFrom then
            for _, spChild in ipairs(spXml) do
                if type(spChild) == "table" and spChild.elem == "Overrides" then
                    for _, ovEl in ipairs(spChild) do
                        if type(ovEl) == "table" and ovEl.elem == "VariantOverride" and type(ovEl.attrib) == "table" then
                            local nid = opt_num(ovEl.attrib.nodeId)
                            local effId = opt_num(ovEl.attrib.effectId)
                            if nid and effId and effId > 0 then
                                local k = tostring(math.floor(nid))
                                if not spVariant[k] then
                                    spVariant[k] = math.floor(effId)
                                end
                            end
                        end
                    end
                end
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
                            local nidInt = math.floor(nid)
                            local sn = sp.nodes and sp.nodes[nidInt]
                            if sn and (sn.type == "Socket" or sn.containJewelSocket) then
                                jewelSocketItems[tostring(nidInt)] = math.floor(iid)
                            end
                        end
                    end
                end
            end
        end

        local resClass = opt_str(sp.curClassName) or className
        local resAsc = opt_str(sp.curAscendClassName) or ""
        if resAsc == "None" then resAsc = "" end
        local explicitNoAsc = (spXml.attrib and (spXml.attrib.ascendancyInternalId == "" or spXml.attrib.ascendClassId == "0"))
        if resAsc == "" and #rawSpecs == 1 and not explicitNoAsc then
            resAsc = ascendClassName
        end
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
            variantOverrides = spVariant,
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
                index = xmlIdx,
                title = extracted.title,
                treeVersion = extracted.treeVersion,
                className = extracted.className,
                ascendClassName = extracted.ascendClassName,
                passiveNodeIds = extracted.passiveNodeIds,
                passiveWeaponSets = extracted.passiveWeaponSets,
                attributeOverrides = extracted.attributeOverrides,
                variantOverrides = extracted.variantOverrides,
                jewelSocketItems = extracted.jewelSocketItems,
            }
            if xmlIdx == activeIdx then
                activeExtracted = extracted
                resolvedActiveSpecIndex = xmlIdx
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
        variantOverrides = activeExtracted.variantOverrides,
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
    if not bossIdx then
        bossIdx = auto_detect_boss_skill_index(b, clearIdx)
    end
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
        ARC_BRIDGE.state.autoResistancePenalty = true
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
                if node.allocMode == 1 or node.allocMode == 2 or node.allocMode == 3 then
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
