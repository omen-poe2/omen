use crate::state::AppPaths;
use chrono::Local;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FilterOverrides {
    #[serde(default = "default_true")]
    pub tiered_and_crafting: bool,
    #[serde(default, alias = "ovHumanRhoa", alias = "ov_human_rhoa")]
    pub human_rhoa_v2: bool,
    #[serde(default)]
    pub campaign_crossbows: bool,
    #[serde(default = "default_true")]
    pub endgame_tier4: bool,
    #[serde(default)]
    pub boss_res_rings: bool,
    #[serde(default)]
    pub spirit_gear: bool,
    #[serde(default)]
    pub coop_partner: bool,
    #[serde(default)]
    pub coop_archetype: Option<String>,
    #[serde(default)]
    pub squad_weapons: bool,
    #[serde(default)]
    pub campaign_salvage: bool,
}

impl Default for FilterOverrides {
    fn default() -> Self {
        Self {
            tiered_and_crafting: true,
            human_rhoa_v2: false,
            campaign_crossbows: false,
            endgame_tier4: true,
            boss_res_rings: false,
            spirit_gear: false,
            coop_partner: false,
            coop_archetype: None,
            squad_weapons: false,
            campaign_salvage: false,
        }
    }
}

pub fn normalize_coop_archetype(raw: Option<&str>) -> &'static str {
    match raw
        .unwrap_or("minion_witch")
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "bow_ranger" | "ranger" | "bow" => "bow_ranger",
        "caster" | "sorceress" | "spell" => "caster",
        "melee" | "warrior" | "monk" | "huntress" => "melee",
        "crossbow" | "crossbow_merc" | "mercenary" | "merc" => "crossbow_merc",
        _ => "minion_witch",
    }
}

fn coop_archetype_display_label(arch: &str) -> &'static str {
    match arch {
        "bow_ranger" => "Bow Ranger",
        "caster" => "Caster",
        "melee" => "Melee",
        "crossbow_merc" | "crossbow" => "Crossbow Merc",
        _ => "Minion Witch",
    }
}

fn default_true() -> bool {
    true
}

pub fn get_config_health(paths: &AppPaths) -> Value {
    if !paths.ini_path.is_file() {
        return json!({
            "exists": false,
            "path": paths.ini_path.to_string_lossy(),
            "checks": []
        });
    }
    let raw = std::fs::read_to_string(&paths.ini_path).unwrap_or_default();
    let mut map: HashMap<String, String> = HashMap::new();
    for line in raw.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with(';') || t.starts_with('[') {
            continue;
        }
        if let Some((k, v)) = t.split_once('=') {
            map.insert(k.trim().to_string(), v.trim().to_string());
        }
    }

    let get_v = |k: &str| map.get(k).cloned();
    let eq = |k: &str, expected: &str| map.get(k).map(|s| s == expected).unwrap_or(false);
    let vol_ok = map
        .get("chat_alert_sound_volume")
        .and_then(|s| s.parse::<i32>().ok())
        .map(|v| v >= 300)
        .unwrap_or(false);

    let checks = vec![
        json!({ "key": "gemcutting_restrictions", "label": "Unlock All-Class Gems (Gemcutting)", "current": get_v("gemcutting_restrictions"), "ideal": "false", "ok": eq("gemcutting_restrictions", "false") }),
        json!({ "key": "apply_item_filter_to_ritual", "label": "Loot Filter Colors in Ritual", "current": get_v("apply_item_filter_to_ritual"), "ideal": "true", "ok": eq("apply_item_filter_to_ritual", "true") }),
        json!({ "key": "screen_shake_v2", "label": "Disable Screen Shake", "current": get_v("screen_shake_v2"), "ideal": "false", "ok": eq("screen_shake_v2", "false") }),
        json!({ "key": "chat_alert_sound_volume", "label": "Audible Whispers in Combat", "current": get_v("chat_alert_sound_volume"), "ideal": "500+", "ok": vol_ok }),
        json!({ "key": "reduce_user_interface_animations", "label": "Instant Snappy Stash/Menus", "current": get_v("reduce_user_interface_animations"), "ideal": "true", "ok": eq("reduce_user_interface_animations", "true") }),
        json!({ "key": "affinity_auto_navigation", "label": "Don't Yank Stash Tab on Ctrl+Click", "current": get_v("affinity_auto_navigation"), "ideal": "false", "ok": eq("affinity_auto_navigation", "false") }),
        json!({ "key": "global_illumination_detail", "label": "Disable Global Illumination (+30% FPS)", "current": get_v("global_illumination_detail"), "ideal": "0", "ok": eq("global_illumination_detail", "0") }),
        json!({ "key": "channel_count", "label": "Low Sound Channels (CPU Relief)", "current": get_v("channel_count"), "ideal": "low", "ok": eq("channel_count", "low") }),
    ];

    json!({
        "exists": true,
        "path": paths.ini_path.to_string_lossy(),
        "checks": checks
    })
}

pub fn backup_config_ini(paths: &AppPaths) -> Value {
    if !paths.ini_path.is_file() {
        return json!({ "ok": false, "error": "Config INI not found" });
    }
    let stamp = Local::now().format("%Y%m%d_%H%M%S").to_string();
    let bak = paths
        .poe2_docs_dir
        .join(format!("poe2_production_Config.ini.bak_{}", stamp));
    match std::fs::copy(&paths.ini_path, &bak) {
        Ok(_) => json!({ "ok": true, "backup": bak.to_string_lossy() }),
        Err(e) => json!({ "ok": false, "error": e.to_string() }),
    }
}

pub fn read_overrides_state(paths: &AppPaths) -> Value {
    let exists = paths.overrides_path.is_file();
    if !exists {
        return json!({
            "exists": false,
            "path": paths.overrides_path.to_string_lossy(),
            "medalDetected": false,
            "tieredAndCrafting": true,
            "humanRhoaV2": false,
            "campaignCrossbows": false,
            "endgameTier4": true,
            "bossResRings": false,
            "spiritGear": false,
            "coopPartner": false,
            "coopArchetype": "minion_witch",
            "squadWeapons": false,
            "campaignSalvage": false
        });
    }
    let txt = std::fs::read_to_string(&paths.overrides_path).unwrap_or_default();
    let has = |pat: &str| Regex::new(pat).map(|r| r.is_match(&txt)).unwrap_or(false);

    let detected_arch = Regex::new(r"(?i)#\s*\[5\]\s*Co-Op Partner Loot\s*\(([^)]+)\)")
        .ok()
        .and_then(|re| re.captures(&txt))
        .and_then(|c| c.get(1))
        .map(|m| {
            let lbl = m.as_str().trim().to_ascii_lowercase();
            if lbl.contains("crossbow") {
                "crossbow_merc"
            } else if lbl.contains("bow") || lbl.contains("ranger") {
                "bow_ranger"
            } else if lbl.contains("caster") {
                "caster"
            } else if lbl.contains("melee") {
                "melee"
            } else {
                "minion_witch"
            }
        })
        .unwrap_or("minion_witch");

    let coop_enabled = has(r"(?m)^#\s*\[5\]\s*Co-Op Partner Loot[^\r\n]*\r?\nShow\s*$")
        || has(r#"(?m)^Show\s*\r?\n\s*BaseType == "Rattling Sceptre""#)
        || has(r#"(?m)^Show\s*\r?\n\s*AreaLevel <= 64\s*\r?\n\s*Rarity Rare\s*\r?\n\s*Class == "Daggers""#);

    json!({
        "exists": true,
        "path": paths.overrides_path.to_string_lossy(),
        "medalDetected": txt.contains("Medal\\"),
        "tieredAndCrafting": has(r"(?m)^Show\s*\r?\n\s*UnidentifiedItemTier >= 5"),
        "humanRhoaV2": has(r#"(?m)^Show\s*\r?\n\s*AreaLevel <= 64\s*\r?\n\s*Rarity Normal Magic Rare\s*\r?\n\s*BaseType == "Alloy Crossbow""#) || has(r#"(?m)^Show\s*\r?\n\s*Rarity Normal Magic Rare\s*\r?\n\s*BaseType == "Alloy Crossbow""#),
        "campaignCrossbows": has(r"(?m)^#\s*\[1\]\s*Campaign Rare Crossbows[^\r\n]*\r?\nShow\s*$"),
        "endgameTier4": has(r"(?m)^Show\s*\r?\n\s*AreaLevel >= 65\s*\r?\n\s*UnidentifiedItemTier >= 4"),
        "bossResRings": has(r#"(?m)^Show\s*\r?\n\s*AreaLevel <= 64\s*\r?\n\s*Class == "Rings""#),
        "spiritGear": has(r#"(?m)^Show\s*\r?\n\s*BaseType == "Solar Amulet""#),
        "coopPartner": coop_enabled,
        "coopArchetype": detected_arch,
        "squadWeapons": has(r#"(?m)^Show\s*\r?\n\s*AreaLevel <= 64\s*\r?\n\s*Rarity Rare\s*\r?\n\s*Class == "Bows" "Quivers" "Quarterstaves""#),
        "campaignSalvage": has(r"(?m)^Show\s*\r?\n\s*AreaLevel <= 64\s*\r?\n\s*Sockets >= 2")
    })
}

pub fn write_overrides_file(paths: &AppPaths, cfg: &FilterOverrides) -> Result<(), std::io::Error> {
    std::fs::create_dir_all(&paths.poe2_docs_dir)?;

    let mut medal_load_block: Option<String> = None;
    let mut medal_active = false;

    if let Ok(old_txt) = std::fs::read_to_string(&paths.overrides_path) {
        if old_txt.contains("Medal\\") {
            medal_active = true;
        }
        if let Ok(re) = Regex::new(r#"(?s)(Show # Medal:[^\r\n]+\r?\n\s*ItemLevel > 100\r?\n\s*CustomAlertSound "Medal\\[^"]+")"#) {
            if let Some(c) = re.captures(&old_txt) {
                medal_load_block = Some(c[1].to_string());
                medal_active = true;
            }
        }
    }

    let find_medal_wav = |prefix: &str| -> Option<String> {
        if !medal_active {
            return None;
        }
        let medal_dir = paths.poe2_docs_dir.join("Medal");
        let entries = std::fs::read_dir(medal_dir).ok()?;
        let mut matches: Vec<String> = entries
            .filter_map(|e| e.ok())
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|n| n.starts_with(prefix) && n.ends_with(".wav"))
            .collect();
        matches.sort();
        matches.into_iter().next()
    };

    let medal_or_builtin = |prefix: &str, vol: u16, builtin_id: u8| -> String {
        if let Some(wav) = find_medal_wav(prefix) {
            format!("\tCustomAlertSound \"Medal\\{}\" {}", wav, vol)
        } else {
            format!("\tPlayAlertSoundPositional {} {}", builtin_id, vol)
        }
    };

    let sound_tier_s = medal_or_builtin("currency_s_b294-", 300, 6);
    let sound_unique_t1 = medal_or_builtin("uniques_t1_", 300, 6);
    let sound_tier_a = medal_or_builtin("sound_builtin_1-", 300, 1);
    let sound_tier_b = medal_or_builtin("sound_builtin_3-", 270, 3);
    let sound_tier_c = medal_or_builtin("sound_builtin_2-", 210, 2);
    let sound_tier_d = medal_or_builtin("sound_builtin_4-", 160, 4);
    let sound_tier_d_soft = medal_or_builtin("sound_builtin_4-", 145, 4);
    let sound_quiet_opt: Option<String> = find_medal_wav("other-")
        .map(|wav| format!("\tCustomAlertSound \"Medal\\{}\"", wav));

    const ALL_GEAR_CLASSES: &str = "\tClass == \"Crossbows\" \"Bows\" \"Quivers\" \"Quarterstaves\" \"One Hand Swords\" \"Two Hand Swords\" \"One Hand Axes\" \"Two Hand Axes\" \"One Hand Maces\" \"Two Hand Maces\" \"Daggers\" \"Claws\" \"Flails\" \"Traps\" \"Spears\" \"Wands\" \"Staves\" \"Sceptres\" \"Foci\" \"Bucklers\" \"Crest Shields\" \"Targes\" \"Tower Shields\" \"Talismans\" \"Body Armours\" \"Helmets\" \"Gloves\" \"Boots\" \"Rings\" \"Amulets\" \"Belts\"";

    let mut lines: Vec<String> = vec![
        "#===============================================================================================================".into(),
        "# Omen — Path of Exile 2 Companion · Tiered Items (All Acts+Maps), 6-Tier Crafting & Co-Op Overrides (Medal-Safe)".into(),
        "# Reload your filter in PoE 2 (Options -> Game -> Filters -> Reload) after toggling!".into(),
        "#===============================================================================================================".into(),
        "".into(),
    ];

    if let Some(mb) = medal_load_block {
        for ml in mb.lines() {
            lines.push(ml.to_string());
        }
        lines.push(String::new());
    }

    let push_block = |lines: &mut Vec<String>, header: &str, enabled: bool, body: &[&str]| {
        lines.push(header.to_string());
        for l in body {
            if enabled {
                lines.push((*l).to_string());
            } else {
                lines.push(format!("# {}", l));
            }
        }
        lines.push(String::new());
    };

    // ── 0A/0B: CHASE UNIQUES & BIS RUNES/IDOLS (HIGHEST PRIORITY) ────────────────────────────
    push_block(
        &mut lines,
        "# [0A] ARC Overdrive v2.0 - Chase Uniques (Belmund's Bandolier, Constricting Command, Death Rush)",
        cfg.human_rhoa_v2,
        &[
            "Show",
            "\tRarity Unique",
            "\tBaseType == \"Loaded Belt\" \"Viper Cap\" \"Emerald Ring\"",
            "\tSetFontSize 45",
            "\tSetTextColor 255 217 74 255",
            "\tSetBorderColor 236 72 172 255",
            "\tSetBackgroundColor 42 12 36 255",
            "\tPlayEffect Pink",
            "\tMinimapIcon 0 Pink Star",
            &sound_unique_t1,
        ],
    );

    push_block(
        &mut lines,
        "# [0B] ARC Overdrive v2.0 - BIS 1.0 Runes, Idols & Perfect Runes (Idol of Sirrius, Alacrity, Stag Idol, Farrul's, Citaqualotl)",
        cfg.human_rhoa_v2,
        &[
            "Show",
            "\tBaseType == \"Greater Rune of Alacrity\" \"Idol of Sirrius\" \"Stag Idol\" \"Farrul's Rune of the Chase\" \"Farrul's Rune of the Hunt\" \"Soul Core of Citaqualotl\" \"Carved Mischief\" \"Perfect Iron Rune\" \"Perfect Storm Rune\" \"Perfect Desert Rune\" \"Perfect Glacial Rune\" \"Perfect Adept Rune\" \"Perfect Robust Rune\"",
            "\tSetFontSize 44",
            "\tSetTextColor 102 236 238 255",
            "\tSetBorderColor 245 197 24 255",
            "\tSetBackgroundColor 22 16 31 255",
            "\tPlayEffect Yellow",
            "\tMinimapIcon 0 Yellow Diamond",
            &sound_tier_a,
        ],
    );

    // ── T5 -> T2: TIERED UNIDENTIFIED ITEMS (ALL ACTS + MAPS, BEFORE GENERIC GEAR!) ──────────
    push_block(
        &mut lines,
        "# [T5-BUILD] Tier 5 Unidentified Jackpot (All Weapons, Offhands, Armour & Jewellery - ALL Acts & Maps)",
        cfg.tiered_and_crafting,
        &[
            "Show",
            "\tUnidentifiedItemTier >= 5",
            "\tRarity Magic Rare",
            ALL_GEAR_CLASSES,
            "\tSetFontSize 45",
            "\tSetTextColor 255 217 74 255",
            "\tSetBorderColor 69 240 248 255",
            "\tSetBackgroundColor 14 58 68 255",
            "\tPlayEffect Cyan",
            "\tMinimapIcon 0 Cyan Star",
            &sound_tier_a,
        ],
    );

    push_block(
        &mut lines,
        "# [T4-BUILD] Tier 4 Unidentified High-Tier (All Weapons, Offhands, Armour & Jewellery - ALL Acts & Maps)",
        cfg.tiered_and_crafting,
        &[
            "Show",
            "\tUnidentifiedItemTier >= 4",
            "\tRarity Magic Rare",
            ALL_GEAR_CLASSES,
            "\tSetFontSize 43",
            "\tSetTextColor 248 243 230 255",
            "\tSetBorderColor 92 240 140 255",
            "\tSetBackgroundColor 16 54 38 255",
            "\tPlayEffect Green",
            "\tMinimapIcon 0 Green Star",
            &sound_tier_b,
        ],
    );

    push_block(
        &mut lines,
        "# [T3-ALL] Tier 3 Unidentified Rare & Magic (All Gear & Jewellery - ALL Acts & Maps)",
        cfg.tiered_and_crafting,
        &[
            "Show",
            "\tUnidentifiedItemTier >= 3",
            "\tRarity Magic Rare",
            ALL_GEAR_CLASSES,
            "\tSetFontSize 41",
            "\tSetTextColor 110 238 245 255",
            "\tSetBorderColor 69 217 230 255",
            "\tSetBackgroundColor 18 32 48 248",
            "\tPlayEffect Cyan Temp",
            "\tMinimapIcon 1 Cyan Diamond",
            &sound_tier_c,
        ],
    );

    push_block(
        &mut lines,
        "# [T2-RARE] Tier 2 Unidentified Rare (All Gear & Jewellery - ALL Acts & Maps)",
        cfg.tiered_and_crafting,
        &[
            "Show",
            "\tUnidentifiedItemTier >= 2",
            "\tRarity Rare",
            ALL_GEAR_CLASSES,
            "\tSetFontSize 39",
            "\tSetTextColor 200 242 248 255",
            "\tSetBorderColor 69 200 218 225",
            "\tSetBackgroundColor 20 24 38 240",
            "\tPlayEffect Cyan Temp",
            "\tMinimapIcon 2 Cyan Circle",
            &sound_tier_d,
        ],
    );

    push_block(
        &mut lines,
        "# [T2-MAGIC-CAMP] Tier 2 Unidentified Magic (Campaign & Early Maps AreaLevel <= 71)",
        cfg.tiered_and_crafting,
        &[
            "Show",
            "\tAreaLevel <= 71",
            "\tUnidentifiedItemTier >= 2",
            "\tRarity Magic",
            ALL_GEAR_CLASSES,
            "\tSetFontSize 38",
            "\tSetTextColor 135 205 255 255",
            "\tSetBorderColor 69 190 220 220",
            "\tSetBackgroundColor 18 24 44 238",
            "\tPlayEffect Blue Temp",
            "\tMinimapIcon 2 Blue Circle",
            &sound_tier_d_soft,
        ],
    );

    push_block(
        &mut lines,
        "# [T2-MAGIC-END] Tier 2 Unidentified Magic Crafting Bases (Endgame AreaLevel >= 72: All Gear & Jewellery)",
        cfg.tiered_and_crafting,
        &[
            "Show",
            "\tAreaLevel >= 72",
            "\tUnidentifiedItemTier >= 2",
            "\tRarity Magic",
            ALL_GEAR_CLASSES,
            "\tSetFontSize 38",
            "\tSetTextColor 135 205 255 255",
            "\tSetBorderColor 69 190 220 220",
            "\tSetBackgroundColor 18 24 44 238",
            "\tMinimapIcon 2 Blue Circle",
            &sound_tier_d_soft,
        ],
    );

    // ── CRAFT-S -> CRAFT-E: CLEAN 6-TIER CRAFTING CURRENCY, ESSENCE & RUNE HIERARCHY ─────────
    push_block(
        &mut lines,
        "# [CRAFT-S] Tier S Crafting Currency (Divine, Mirror, Hinekora, Perfect Exalt/Chaos/Jeweller's, Sovereign, Bloodvials, Top Alloys)",
        cfg.tiered_and_crafting,
        &[
            "Show",
            "\tClass == \"Stackable Currency\" \"Incubators\"",
            "\tBaseType == \"Mirror of Kalandra\" \"Hinekora's Lock\" \"Divine Orb\" \"Perfect Jeweller's Orb\" \"Perfect Exalted Orb\" \"Perfect Chaos Orb\" \"Vaal Cultivation Orb\" \"Fracturing Orb\" \"Sovereign Iron\" \"Eternal Gold\" \"Bloodvial of Sevira\" \"Bloodvial of Eldra\" \"Bloodvial of Komaki\" \"Bloodvial of Rithva\" \"Mark of Silas\" \"Undying Hide\" \"Ancient Collarbone\" \"Ancient Jawbone\" \"Ancient Rib\" \"Celestial Alloy\" \"Transcendent Alloy\" \"Perfect Flux\" \"The Runebinder's Alloy\" \"The Runefather's Alloy\" \"Albino Rhoa Feather\" \"Olroth's Crest of the Sun\" \"Thaumaturgic Flux (Level 20)\"",
            "\tSetFontSize 45",
            "\tSetTextColor 210 24 48 255",
            "\tSetBorderColor 244 64 78 255",
            "\tSetBackgroundColor 248 243 230 255",
            "\tPlayEffect Red",
            "\tMinimapIcon 0 Red Star",
            &sound_tier_s,
        ],
    );

    push_block(
        &mut lines,
        "# [CRAFT-A] Tier A High-Value Crafting (Greater Jeweller's/Exalt/Chaos, Perfect Regal, Annul, Chance, GCP, Infusers, Corrupted & Perfect Essences)",
        cfg.tiered_and_crafting,
        &[
            "Show",
            "\tClass == \"Stackable Currency\" \"Incubators\"",
            "\tBaseType == \"Greater Jeweller's Orb\" \"Greater Exalted Orb\" \"Greater Chaos Orb\" \"Perfect Regal Orb\" \"Orb of Annulment\" \"Orb of Chance\" \"Gemcutter's Prism\" \"Sanguine Iron\" \"Raw Bloodstone\" \"Auric Gold\" \"Vermilion Gold\" \"Incurable Hide\" \"Altered Collarbone\" \"Preserved Collarbone\" \"Preserved Cranium\" \"Sovereign Alloy\" \"Ancient Infuser\" \"Architect's Orb\" \"Cryptic Key\" \"Crystallised Corruption\" \"Kamasa's Orb of Sacrifice\" \"Kopec's Orb of Sacrifice\" \"Liquid Verisium\" \"Orb of Extraction\" \"Shattered Triskelion\" \"Vaal Armourer's Infuser\" \"Vaal Blacksmith's Infuser\" \"Vaal Catalysing Infuser\" \"Veridical Starlit Ore\" \"Void Flux\" \"Warding Starlit Ore\" \"Essence of Horror\" \"Essence of Hysteria\" \"Essence of Insanity\" \"Essence of the Breach\" \"Essence of Delirium\" \"Essence of the Abyss\" \"Essence of the Sanguar\" \"Bloodbound Essence\" \"Perfect Essence of Abrasion\" \"Perfect Essence of Alacrity\" \"Perfect Essence of Battle\" \"Perfect Essence of Command\" \"Perfect Essence of Electricity\" \"Perfect Essence of Enhancement\" \"Perfect Essence of Flames\" \"Perfect Essence of Grounding\" \"Perfect Essence of Haste\" \"Perfect Essence of Ice\" \"Perfect Essence of Insulation\" \"Perfect Essence of Opulence\" \"Perfect Essence of Ruin\" \"Perfect Essence of Seeking\" \"Perfect Essence of Sorcery\" \"Perfect Essence of Thawing\" \"Perfect Essence of the Body\" \"Perfect Essence of the Infinite\" \"Perfect Essence of the Mind\"",
            "\tSetFontSize 44",
            "\tSetTextColor 248 243 230 255",
            "\tSetBorderColor 255 217 74 255",
            "\tSetBackgroundColor 178 24 42 255",
            "\tPlayEffect Red",
            "\tMinimapIcon 0 Red Circle",
            &sound_tier_a,
        ],
    );

    push_block(
        &mut lines,
        "# [CRAFT-B] Tier B Strong Crafting (Exalted Orb, Chaos Orb, Greater Regal, Perfect Trans/Aug, Preserved Bones, Crimson Iron, Greater Essences)",
        cfg.tiered_and_crafting,
        &[
            "Show",
            "\tClass == \"Stackable Currency\" \"Incubators\"",
            "\tBaseType == \"Exalted Orb\" \"Chaos Orb\" \"Greater Regal Orb\" \"Perfect Orb of Transmutation\" \"Perfect Orb of Augmentation\" \"Preserved Jawbone\" \"Preserved Rib\" \"Crimson Iron\" \"Scarlet Hide\" \"Sanguar Oil\" \"Sanguar Resin\" \"Sanguar Thread\" \"Blazing Flux\" \"Chilling Flux\" \"Core Destabiliser\" \"Crackling Flux\" \"Prismatic Alloy\" \"Protective Alloy\" \"Starlit Ore\" \"Vaal Arcanist's Infuser\" \"Vaal Siphoner\" \"Yaomac's Orb of Sacrifice\" \"Yugul's Orb of Sacrifice\" \"Essence of Enhancement\" \"Greater Essence of Abrasion\" \"Greater Essence of Alacrity\" \"Greater Essence of Battle\" \"Greater Essence of Command\" \"Greater Essence of Electricity\" \"Greater Essence of Enhancement\" \"Greater Essence of Flames\" \"Greater Essence of Grounding\" \"Greater Essence of Haste\" \"Greater Essence of Ice\" \"Greater Essence of Insulation\" \"Greater Essence of Opulence\" \"Greater Essence of Ruin\" \"Greater Essence of Seeking\" \"Greater Essence of Sorcery\" \"Greater Essence of Thawing\" \"Greater Essence of the Body\" \"Greater Essence of the Infinite\" \"Greater Essence of the Mind\"",
            "\tSetFontSize 42",
            "\tSetTextColor 18 14 24 255",
            "\tSetBorderColor 248 243 230 255",
            "\tSetBackgroundColor 235 130 24 255",
            "\tPlayEffect Orange",
            "\tMinimapIcon 0 Orange Circle",
            &sound_tier_b,
        ],
    );

    push_block(
        &mut lines,
        "# [CRAFT-C] Tier C Everyday Crafting (Alchemy, Vaal, Regal, Artificer's, Lesser Jeweller's, Greater Trans/Aug, Bauble, Normal Essences)",
        cfg.tiered_and_crafting,
        &[
            "Show",
            "\tClass == \"Stackable Currency\" \"Incubators\"",
            "\tBaseType == \"Orb of Alchemy\" \"Vaal Orb\" \"Regal Orb\" \"Artificer's Orb\" \"Lesser Jeweller's Orb\" \"Greater Orb of Transmutation\" \"Greater Orb of Augmentation\" \"Glassblower's Bauble\" \"Adaptive Alloy\" \"Cyclonic Alloy\" \"Exceptional Verisium\" \"Mystic Alloy\" \"Revered Starlit Ore\" \"Swift Alloy\" \"Uhtred's Crest of the Chalice\" \"Venerable Starlit Ore\" \"Essence of Abrasion\" \"Essence of Alacrity\" \"Essence of Battle\" \"Essence of Command\" \"Essence of Electricity\" \"Essence of Flames\" \"Essence of Grounding\" \"Essence of Haste\" \"Essence of Ice\" \"Essence of Insulation\" \"Essence of Opulence\" \"Essence of Ruin\" \"Essence of Seeking\" \"Essence of Sorcery\" \"Essence of Thawing\" \"Essence of the Body\" \"Essence of the Infinite\" \"Essence of the Mind\"",
            "\tSetFontSize 40",
            "\tSetTextColor 248 205 42 255",
            "\tSetBorderColor 245 197 24 255",
            "\tSetBackgroundColor 42 20 56 250",
            "\tPlayEffect Yellow Temp",
            "\tMinimapIcon 1 Yellow Circle",
            &sound_tier_c,
        ],
    );

    push_block(
        &mut lines,
        "# [CRAFT-C-RUNES] Tier C Greater Socketable Runes (Cleanly Separated Above Normal/Lesser Runes)",
        cfg.tiered_and_crafting,
        &[
            "Show",
            "\tBaseType == \"Greater Adept Rune\" \"Greater Body Rune\" \"Greater Charging Rune\" \"Greater Desert Rune\" \"Greater Glacial Rune\" \"Greater Inspiration Rune\" \"Greater Iron Rune\" \"Greater Mind Rune\" \"Greater Rebirth Rune\" \"Greater Resolve Rune\" \"Greater Robust Rune\" \"Greater Stone Rune\" \"Greater Storm Rune\" \"Greater Ward Rune\"",
            "\tSetFontSize 40",
            "\tSetTextColor 145 235 245 255",
            "\tSetBorderColor 245 197 24 255",
            "\tSetBackgroundColor 34 22 52 248",
            "\tPlayEffect Yellow Temp",
            "\tMinimapIcon 1 Yellow Diamond",
            &sound_tier_c,
        ],
    );

    push_block(
        &mut lines,
        "# [CRAFT-D] Tier D Quality & Lesser Crafting (Whetstone, Scrap, Etcher, Chance Shard, Gnawed Bones, Lesser Essences - Subtle Ping Only)",
        cfg.tiered_and_crafting,
        &[
            "Show",
            "\tClass == \"Stackable Currency\" \"Incubators\"",
            "\tBaseType == \"Blacksmith's Whetstone\" \"Armourer's Scrap\" \"Arcanist's Etcher\" \"Chance Shard\" \"Gnawed Collarbone\" \"Gnawed Jawbone\" \"Gnawed Rib\" \"Expansive Alloy\" \"Medved's Crest of the Circle\" \"Runic Alloy\" \"Vorana's Crest of the Scythe\" \"Lesser Essence of Abrasion\" \"Lesser Essence of Alacrity\" \"Lesser Essence of Battle\" \"Lesser Essence of Command\" \"Lesser Essence of Electricity\" \"Lesser Essence of Enhancement\" \"Lesser Essence of Flames\" \"Lesser Essence of Grounding\" \"Lesser Essence of Haste\" \"Lesser Essence of Ice\" \"Lesser Essence of Insulation\" \"Lesser Essence of Opulence\" \"Lesser Essence of Ruin\" \"Lesser Essence of Seeking\" \"Lesser Essence of Sorcery\" \"Lesser Essence of Thawing\" \"Lesser Essence of the Body\" \"Lesser Essence of the Infinite\" \"Lesser Essence of the Mind\"",
            "\tSetFontSize 37",
            "\tSetTextColor 232 220 185 255",
            "\tSetBorderColor 150 130 75 215",
            "\tSetBackgroundColor 24 26 38 235",
            "\tMinimapIcon 2 White Circle",
            &sound_tier_d,
        ],
    );

    push_block(
        &mut lines,
        "# [CRAFT-D-RUNES] Tier D Mid-Tier Normal Runes (Subtle Ping, No Loud Beam)",
        cfg.tiered_and_crafting,
        &[
            "Show",
            "\tBaseType == \"Adept Rune\" \"Body Rune\" \"Charging Rune\" \"Desert Rune\" \"Glacial Rune\" \"Inspiration Rune\" \"Iron Rune\" \"Mind Rune\" \"Rebirth Rune\" \"Resolve Rune\" \"Robust Rune\" \"Stone Rune\" \"Storm Rune\" \"Ward Rune\"",
            "\tSetFontSize 37",
            "\tSetTextColor 165 215 228 245",
            "\tSetBorderColor 95 155 170 200",
            "\tSetBackgroundColor 22 26 38 230",
            "\tMinimapIcon 2 White Diamond",
            &sound_tier_d_soft,
        ],
    );

    let mut craft_e_body: Vec<&str> = vec![
        "Show",
        "\tAreaLevel <= 71",
        "\tClass == \"Stackable Currency\"",
        "\tBaseType == \"Orb of Transmutation\" \"Orb of Augmentation\" \"Scroll of Wisdom\" \"Alchemy Shard\" \"Artificer's Shard\" \"Regal Shard\" \"Transmutation Shard\"",
        "\tSetFontSize 34",
        "\tSetTextColor 165 160 150 225",
        "\tSetBorderColor 90 88 84 160",
        "\tSetBackgroundColor 16 16 24 205",
    ];
    if let Some(ref q) = sound_quiet_opt {
        craft_e_body.push(q.as_str());
        craft_e_body.push("\tEnableDropSoundIfAlertSound");
    }
    push_block(
        &mut lines,
        "# [CRAFT-E] Tier E Basic Orbs, Shards & Scrolls (Compact & Quiet in Campaign/Early Maps; Strict Hides in High Maps)",
        cfg.tiered_and_crafting,
        &craft_e_body,
    );

    let mut craft_e_runes_body: Vec<&str> = vec![
        "Show",
        "\tAreaLevel <= 64",
        "\tBaseType == \"Lesser Adept Rune\" \"Lesser Body Rune\" \"Lesser Charging Rune\" \"Lesser Desert Rune\" \"Lesser Glacial Rune\" \"Lesser Inspiration Rune\" \"Lesser Iron Rune\" \"Lesser Mind Rune\" \"Lesser Rebirth Rune\" \"Lesser Resolve Rune\" \"Lesser Robust Rune\" \"Lesser Stone Rune\" \"Lesser Storm Rune\" \"Lesser Ward Rune\"",
        "\tSetFontSize 34",
        "\tSetTextColor 140 165 175 220",
        "\tSetBorderColor 80 100 110 155",
        "\tSetBackgroundColor 16 18 26 200",
    ];
    if let Some(ref q) = sound_quiet_opt {
        craft_e_runes_body.push(q.as_str());
        craft_e_runes_body.push("\tEnableDropSoundIfAlertSound");
    }
    push_block(
        &mut lines,
        "# [CRAFT-E-RUNES] Tier E Lesser Runes (Compact & Quiet in Campaign; Maps Let Strict Filter Hide Them)",
        cfg.tiered_and_crafting,
        &craft_e_runes_body,
    );

    // ── 0C1..0E: HUMAN RHOA V2.0 BUILD BASES (AFTER TIERED RULES SO T2-T5 GET TIERED JACKPOT!) ─
    push_block(
        &mut lines,
        "# [0C1] ARC Overdrive v2.0 - Campaign Human Rhoa Crossbow Bases (Acts 1-6: Alloy -Move Penalty, Bleak +1 Bolt, Esoteric Merging)",
        cfg.human_rhoa_v2,
        &[
            "Show",
            "\tAreaLevel <= 64",
            "\tRarity Normal Magic Rare",
            "\tBaseType == \"Alloy Crossbow\" \"Varnished Crossbow\" \"Bleak Crossbow\" \"Esoteric Crossbow\"",
            "\tSetFontSize 42",
            "\tSetTextColor 248 243 230 255",
            "\tSetBorderColor 245 197 24 255",
            "\tSetBackgroundColor 18 40 52 250",
            "\tPlayEffect Cyan",
            "\tMinimapIcon 1 Cyan Star",
            &sound_tier_c,
        ],
    );

    push_block(
        &mut lines,
        "# [0C2] ARC Overdrive v2.0 - Endgame Human Rhoa BIS Crossbow Bases (Intricate -Move Penalty BIS, Engraved +1 Bolt, Extravagant Merging!)",
        cfg.human_rhoa_v2,
        &[
            "Show",
            "\tAreaLevel >= 65",
            "\tRarity Normal Magic Rare",
            "\tBaseType == \"Intricate Crossbow\" \"Engraved Crossbow\" \"Extravagant Crossbow\"",
            "\tSetFontSize 43",
            "\tSetTextColor 248 243 230 255",
            "\tSetBorderColor 245 197 24 255",
            "\tSetBackgroundColor 18 40 52 255",
            "\tPlayEffect Cyan",
            "\tMinimapIcon 0 Cyan Star",
            &sound_tier_b,
        ],
    );

    push_block(
        &mut lines,
        "# [0D] ARC Overdrive v2.0 - Human Rhoa Pure-Evasion Chests (Corsair Coat, Falconer's Jacket, Exquisite Vest)",
        cfg.human_rhoa_v2,
        &[
            "Show",
            "\tRarity Rare",
            "\tBaseType == \"Corsair Coat\" \"Falconer's Jacket\" \"Exquisite Vest\"",
            "\tSetFontSize 42",
            "\tSetTextColor 248 243 230 255",
            "\tSetBorderColor 92 224 123 255",
            "\tSetBackgroundColor 18 42 32 250",
            "\tPlayEffect Green",
            "\tMinimapIcon 1 Green Hexagon",
            &sound_tier_c,
        ],
    );

    push_block(
        &mut lines,
        "# [0E] ARC Overdrive v2.0 - Endgame Human Rhoa Pure-Evasion Crafting Bases (ilvl 75+ Normal/Magic)",
        cfg.human_rhoa_v2,
        &[
            "Show",
            "\tItemLevel >= 75",
            "\tRarity Normal Magic",
            "\tBaseType == \"Corsair Coat\" \"Falconer's Jacket\"",
            "\tSetFontSize 40",
            "\tSetTextColor 92 224 123 255",
            "\tSetBorderColor 92 224 123 255",
            "\tSetBackgroundColor 22 16 31 245",
            "\tPlayEffect Green Temp",
            "\tMinimapIcon 2 Green Hexagon",
        ],
    );

    push_block(
        &mut lines,
        "# [1] Campaign Rare Crossbows (Acts 1-6)",
        cfg.campaign_crossbows,
        &[
            "Show",
            "\tAreaLevel <= 64",
            "\tRarity Rare",
            "\tClass == \"Crossbows\"",
            "\tSetFontSize 40",
            "\tSetTextColor 248 243 230 255",
            "\tSetBorderColor 69 217 230 255",
            "\tSetBackgroundColor 22 16 31 245",
            "\tPlayEffect Cyan Temp",
            "\tMinimapIcon 2 Cyan Cross",
            &sound_tier_c,
        ],
    );

    push_block(
        &mut lines,
        "# [2] Endgame Tier 4-5 Unidentified Gear (Fallback if Tiered Pack Disabled)",
        cfg.endgame_tier4,
        &[
            "Show",
            "\tAreaLevel >= 65",
            "\tUnidentifiedItemTier >= 4",
            "\tRarity Rare",
            ALL_GEAR_CLASSES,
            "\tSetFontSize 42",
            "\tSetTextColor 248 243 230 255",
            "\tSetBorderColor 92 224 123 255",
            "\tSetBackgroundColor 22 16 31 250",
            "\tPlayEffect Green",
            "\tMinimapIcon 1 Green Star",
            &sound_tier_b,
        ],
    );

    push_block(
        &mut lines,
        "# [3] Boss Resistance Rings (Act 1 Geonor Cold / Act 2 Jamanra Light / Act 3 Fire-Chaos)",
        cfg.boss_res_rings,
        &[
            "Show",
            "\tAreaLevel <= 64",
            "\tClass == \"Rings\"",
            "\tBaseType == \"Sapphire Ring\" \"Topaz Ring\" \"Ruby Ring\" \"Amethyst Ring\" \"Prismatic Ring\"",
            "\tRarity Normal Magic Rare",
            "\tSetFontSize 38",
            "\tSetTextColor 248 243 230 255",
            "\tSetBorderColor 69 217 230 255",
            "\tSetBackgroundColor 22 16 31 245",
            "\tPlayEffect Cyan Temp",
            "\tMinimapIcon 2 Cyan Diamond",
        ],
    );

    push_block(
        &mut lines,
        "# [4] Spirit Solar Amulets (Permanent Spirit Amulet Base)",
        cfg.spirit_gear,
        &[
            "Show",
            "\tBaseType == \"Solar Amulet\"",
            "\tRarity Normal Magic Rare",
            "\tSetFontSize 40",
            "\tSetTextColor 248 243 230 255",
            "\tSetBorderColor 218 52 152 255",
            "\tSetBackgroundColor 22 16 31 245",
            "\tPlayEffect Pink Temp",
            "\tMinimapIcon 2 Pink Circle",
        ],
    );

    let coop_arch = normalize_coop_archetype(cfg.coop_archetype.as_deref());
    let coop_label = coop_archetype_display_label(coop_arch);
    let coop_hdr_a = format!("# [5] Co-Op Partner Loot ({})", coop_label);
    let coop_hdr_b = format!("# [5B] Co-Op Partner Loot ({}) - Secondary", coop_label);

    match coop_arch {
        "bow_ranger" => {
            push_block(
                &mut lines,
                &coop_hdr_a,
                cfg.coop_partner,
                &[
                    "Show",
                    "\tAreaLevel <= 64",
                    "\tRarity Rare",
                    "\tClass == \"Bows\" \"Quivers\"",
                    "\tSetFontSize 40",
                    "\tSetTextColor 248 243 230 255",
                    "\tSetBorderColor 218 52 152 255",
                    "\tSetBackgroundColor 36 16 42 250",
                    "\tPlayEffect Pink Temp",
                    "\tMinimapIcon 1 Pink Triangle",
                ],
            );
            push_block(
                &mut lines,
                &coop_hdr_b,
                cfg.coop_partner,
                &[
                    "Show",
                    "\tAreaLevel >= 65",
                    "\tUnidentifiedItemTier >= 3",
                    "\tRarity Rare",
                    "\tClass == \"Bows\" \"Quivers\"",
                    "\tSetFontSize 40",
                    "\tSetTextColor 248 243 230 255",
                    "\tSetBorderColor 218 52 152 255",
                    "\tSetBackgroundColor 22 16 31 245",
                    "\tPlayEffect Pink Temp",
                    "\tMinimapIcon 2 Pink Triangle",
                ],
            );
        }
        "caster" => {
            push_block(
                &mut lines,
                &coop_hdr_a,
                cfg.coop_partner,
                &[
                    "Show",
                    "\tAreaLevel <= 64",
                    "\tRarity Rare",
                    "\tClass == \"Wands\" \"Staves\" \"Foci\"",
                    "\tSetFontSize 40",
                    "\tSetTextColor 248 243 230 255",
                    "\tSetBorderColor 218 52 152 255",
                    "\tSetBackgroundColor 36 16 42 250",
                    "\tPlayEffect Pink Temp",
                    "\tMinimapIcon 1 Pink Triangle",
                ],
            );
            push_block(
                &mut lines,
                &coop_hdr_b,
                cfg.coop_partner,
                &[
                    "Show",
                    "\tAreaLevel >= 65",
                    "\tUnidentifiedItemTier >= 3",
                    "\tRarity Rare",
                    "\tClass == \"Wands\" \"Staves\" \"Foci\"",
                    "\tSetFontSize 40",
                    "\tSetTextColor 248 243 230 255",
                    "\tSetBorderColor 218 52 152 255",
                    "\tSetBackgroundColor 22 16 31 245",
                    "\tPlayEffect Pink Temp",
                    "\tMinimapIcon 2 Pink Triangle",
                ],
            );
        }
        "melee" => {
            push_block(
                &mut lines,
                &coop_hdr_a,
                cfg.coop_partner,
                &[
                    "Show",
                    "\tAreaLevel <= 64",
                    "\tRarity Rare",
                    "\tClass == \"One Hand Maces\" \"Two Hand Maces\" \"One Hand Swords\" \"Two Hand Swords\" \"One Hand Axes\" \"Two Hand Axes\" \"Daggers\" \"Claws\" \"Flails\" \"Quarterstaves\" \"Spears\" \"Bucklers\" \"Crest Shields\" \"Targes\" \"Tower Shields\"",
                    "\tSetFontSize 40",
                    "\tSetTextColor 248 243 230 255",
                    "\tSetBorderColor 218 52 152 255",
                    "\tSetBackgroundColor 36 16 42 250",
                    "\tPlayEffect Pink Temp",
                    "\tMinimapIcon 1 Pink Triangle",
                ],
            );
            push_block(
                &mut lines,
                &coop_hdr_b,
                cfg.coop_partner,
                &[
                    "Show",
                    "\tAreaLevel >= 65",
                    "\tUnidentifiedItemTier >= 3",
                    "\tRarity Rare",
                    "\tClass == \"One Hand Maces\" \"Two Hand Maces\" \"One Hand Swords\" \"Two Hand Swords\" \"One Hand Axes\" \"Two Hand Axes\" \"Daggers\" \"Claws\" \"Flails\" \"Quarterstaves\" \"Spears\" \"Bucklers\" \"Crest Shields\" \"Targes\" \"Tower Shields\"",
                    "\tSetFontSize 40",
                    "\tSetTextColor 248 243 230 255",
                    "\tSetBorderColor 218 52 152 255",
                    "\tSetBackgroundColor 22 16 31 245",
                    "\tPlayEffect Pink Temp",
                    "\tMinimapIcon 2 Pink Triangle",
                ],
            );
        }
        "crossbow_merc" => {
            push_block(
                &mut lines,
                &coop_hdr_a,
                cfg.coop_partner,
                &[
                    "Show",
                    "\tAreaLevel <= 64",
                    "\tRarity Rare",
                    "\tClass == \"Crossbows\"",
                    "\tSetFontSize 40",
                    "\tSetTextColor 248 243 230 255",
                    "\tSetBorderColor 218 52 152 255",
                    "\tSetBackgroundColor 36 16 42 250",
                    "\tPlayEffect Pink Temp",
                    "\tMinimapIcon 1 Pink Triangle",
                ],
            );
            push_block(
                &mut lines,
                &coop_hdr_b,
                cfg.coop_partner,
                &[
                    "Show",
                    "\tAreaLevel >= 65",
                    "\tUnidentifiedItemTier >= 3",
                    "\tRarity Rare",
                    "\tClass == \"Crossbows\"",
                    "\tSetFontSize 40",
                    "\tSetTextColor 248 243 230 255",
                    "\tSetBorderColor 218 52 152 255",
                    "\tSetBackgroundColor 22 16 31 245",
                    "\tPlayEffect Pink Temp",
                    "\tMinimapIcon 2 Pink Triangle",
                ],
            );
        }
        _ => {
            push_block(
                &mut lines,
                &coop_hdr_a,
                cfg.coop_partner,
                &[
                    "Show",
                    "\tBaseType == \"Rattling Sceptre\"",
                    "\tRarity Normal Magic Rare",
                    "\tSetFontSize 41",
                    "\tSetTextColor 248 243 230 255",
                    "\tSetBorderColor 218 52 152 255",
                    "\tSetBackgroundColor 36 16 42 250",
                    "\tPlayEffect Pink Temp",
                    "\tMinimapIcon 1 Pink Triangle",
                ],
            );
            push_block(
                &mut lines,
                &coop_hdr_b,
                cfg.coop_partner,
                &[
                    "Show",
                    "\tAreaLevel <= 64",
                    "\tRarity Rare",
                    "\tClass == \"Sceptres\" \"Foci\" \"Wands\"",
                    "\tSetFontSize 38",
                    "\tSetTextColor 248 243 230 255",
                    "\tSetBorderColor 218 52 152 255",
                    "\tSetBackgroundColor 22 16 31 240",
                    "\tPlayEffect Pink Temp",
                    "\tMinimapIcon 2 Pink Triangle",
                ],
            );
        }
    }

    push_block(
        &mut lines,
        "# [6] All-Class Squad Leveling Weapons (Raider Gold)",
        cfg.squad_weapons,
        &[
            "Show",
            "\tAreaLevel <= 64",
            "\tRarity Rare",
            "\tClass == \"Bows\" \"Quivers\" \"Quarterstaves\" \"One Hand Swords\" \"Two Hand Swords\" \"One Hand Axes\" \"Two Hand Axes\" \"One Hand Maces\" \"Two Hand Maces\" \"Daggers\" \"Claws\" \"Flails\" \"Traps\" \"Spears\" \"Wands\" \"Staves\" \"Sceptres\" \"Foci\" \"Bucklers\" \"Crest Shields\" \"Targes\" \"Tower Shields\" \"Talismans\"",
            "\tSetFontSize 38",
            "\tSetTextColor 248 243 230 255",
            "\tSetBorderColor 245 197 24 255",
            "\tSetBackgroundColor 22 16 31 240",
            "\tPlayEffect Yellow Temp",
            "\tMinimapIcon 2 Yellow Triangle",
        ],
    );

    push_block(
        &mut lines,
        "# [7] Campaign 2-Socket Salvage Helper (Artificer's Shards)",
        cfg.campaign_salvage,
        &[
            "Show",
            "\tAreaLevel <= 64",
            "\tSockets >= 2",
            "\tRarity Normal Magic",
            "\tSetFontSize 36",
            "\tSetTextColor 69 217 230 255",
            "\tSetBorderColor 69 217 230 255",
            "\tSetBackgroundColor 22 16 31 235",
            "\tPlayEffect Cyan Temp",
        ],
    );

    std::fs::write(&paths.overrides_path, lines.join("\r\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn overrides_roundtrip_orders_tiered_before_generic_and_preserves_medal() {
        let tmp = std::env::temp_dir().join(format!("arc_poe_files_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let medal = tmp.join("Medal");
        std::fs::create_dir_all(&medal).unwrap();
        for f in [
            "load-97060049.wav",
            "currency_s_b294-6e458f2a.wav",
            "uniques_t1_b335-6e458f2a.wav",
            "sound_builtin_1-731de0d9.wav",
            "sound_builtin_2-90b4a7bf.wav",
            "sound_builtin_3-134274f3.wav",
            "sound_builtin_4-230f4953.wav",
            "other-e2ec8a77.wav",
        ] {
            std::fs::write(medal.join(f), b"RIFF").unwrap();
        }
        let ov_path = tmp.join("ARC_Raiders_Custom_Overrides.filter");
        std::fs::write(
            &ov_path,
            "Show # Medal: marks item filter loads; matches no item\r\n\tItemLevel > 100\r\n\tCustomAlertSound \"Medal\\load-97060049.wav\"\r\n",
        )
        .unwrap();

        let paths = AppPaths {
            app_data_dir: tmp.clone(),
            resource_dir: PathBuf::new(),
            poe2_docs_dir: tmp.clone(),
            build_planner_dir: tmp.join("BuildPlanner"),
            ini_path: tmp.join("ini.ini"),
            overrides_path: ov_path.clone(),
            config_path: tmp.join("config.json"),
            state_path: tmp.join("state.json"),
        };

        let cfg = FilterOverrides {
            tiered_and_crafting: true,
            human_rhoa_v2: true,
            campaign_crossbows: true,
            endgame_tier4: true,
            boss_res_rings: false,
            spirit_gear: true,
            coop_partner: true,
            coop_archetype: None,
            squad_weapons: false,
            campaign_salvage: false,
        };
        write_overrides_file(&paths, &cfg).unwrap();
        let written = std::fs::read_to_string(&ov_path).unwrap();
        let st = read_overrides_state(&paths);

        assert_eq!(st["medalDetected"], true);
        assert_eq!(st["tieredAndCrafting"], true);
        assert_eq!(st["humanRhoaV2"], true);
        assert_eq!(st["coopPartner"], true);
        assert_eq!(st["coopArchetype"], "minion_witch");
        assert!(!written.contains("Oops"), "Loot filter must not contain hardcoded personal names");
        assert!(written.contains("# [5] Co-Op Partner Loot (Minion Witch)"));

        // Verify all 5 archetypes round-trip cleanly (including legacy "crossbow" alias -> "crossbow_merc")
        assert_eq!(normalize_coop_archetype(Some("crossbow")), "crossbow_merc");
        assert_eq!(normalize_coop_archetype(Some("crossbow_merc")), "crossbow_merc");
        assert_eq!(normalize_coop_archetype(Some("merc")), "crossbow_merc");
        for (arch, expected_label, expected_needle) in [
            ("bow_ranger", "Bow Ranger", "\"Bows\" \"Quivers\""),
            ("caster", "Caster", "\"Wands\" \"Staves\" \"Foci\""),
            ("melee", "Melee", "\"Quarterstaves\" \"Spears\" \"Bucklers\""),
            ("crossbow_merc", "Crossbow Merc", "\"Crossbows\""),
            ("minion_witch", "Minion Witch", "\"Rattling Sceptre\""),
        ] {
            let mut c2 = cfg.clone();
            c2.coop_archetype = Some(arch.to_string());
            write_overrides_file(&paths, &c2).unwrap();
            let w2 = std::fs::read_to_string(&ov_path).unwrap();
            let st2 = read_overrides_state(&paths);
            assert!(w2.contains(&format!("# [5] Co-Op Partner Loot ({expected_label})")));
            assert!(w2.contains(expected_needle));
            assert!(!w2.contains("\"Shields\""), "PoE 2 rejects standalone \"Shields\" class in filter");
            assert!(!w2.contains("Oops"));
            assert_eq!(st2["coopPartner"], true);
            assert_eq!(st2["coopArchetype"], arch);
        }

        // Tiered unidentified items MUST appear BEFORE generic Alloy/Campaign Crossbow rules!
        let pos_t5 = written.find("[T5-BUILD]").unwrap();
        let pos_t2 = written.find("[T2-RARE]").unwrap();
        let pos_craft_s = written.find("[CRAFT-S]").unwrap();
        let pos_craft_e = written.find("[CRAFT-E]").unwrap();
        let pos_xbow = written.find("[0C1]").unwrap();
        assert!(pos_t5 < pos_t2 && pos_t2 < pos_craft_s && pos_craft_s < pos_craft_e && pos_craft_e < pos_xbow);
        assert!(written.contains("Omen — Path of Exile 2 Companion"));
        assert!(written.contains("Medal\\load-97060049.wav"));
        assert!(written.contains("Medal\\currency_s_b294-6e458f2a.wav"));
        assert!(written.contains("Medal\\sound_builtin_4-230f4953.wav"));
        // v7.2.0: Universal 1.0 classes & default FilterOverrides de-hardcoding
        let def_ov = FilterOverrides::default();
        assert!(!def_ov.human_rhoa_v2);
        assert!(!def_ov.campaign_crossbows);
        assert!(def_ov.tiered_and_crafting);
        assert!(written.contains("\"One Hand Axes\" \"Two Hand Axes\""));
        assert!(written.contains("\"Claws\" \"Flails\" \"Traps\""));
        assert!(
            !written.contains("\"Shields\""),
            "PoE 2 rejects standalone \"Shields\" filter class"
        );
        assert!(written.contains("\"Bucklers\" \"Crest Shields\" \"Targes\" \"Tower Shields\""));
        assert!(written.contains("\"Essence of the Sanguar\""));
        assert!(written.contains("\"Bloodbound Essence\""));

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
