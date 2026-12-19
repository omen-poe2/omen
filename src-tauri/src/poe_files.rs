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
    pub squad_weapons: bool,
    #[serde(default)]
    pub campaign_salvage: bool,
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
        json!({ "key": "gemcutting_restrictions", "label": "Unlock All-Class Gems (Gemling!)", "current": get_v("gemcutting_restrictions"), "ideal": "false", "ok": eq("gemcutting_restrictions", "false") }),
        json!({ "key": "apply_item_filter_to_ritual", "label": "ARC Filter Colors in Ritual", "current": get_v("apply_item_filter_to_ritual"), "ideal": "true", "ok": eq("apply_item_filter_to_ritual", "true") }),
        json!({ "key": "screen_shake_v2", "label": "Disable Rapid-Fire Screen Shake", "current": get_v("screen_shake_v2"), "ideal": "false", "ok": eq("screen_shake_v2", "false") }),
        json!({ "key": "chat_alert_sound_volume", "label": "Audible Whispers Over Gunfire", "current": get_v("chat_alert_sound_volume"), "ideal": "500+", "ok": vol_ok }),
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
            "campaignCrossbows": true,
            "endgameTier4": true,
            "bossResRings": false,
            "spiritGear": false,
            "coopPartner": false,
            "squadWeapons": false,
            "campaignSalvage": false
        });
    }
    let txt = std::fs::read_to_string(&paths.overrides_path).unwrap_or_default();
    let has = |pat: &str| Regex::new(pat).map(|r| r.is_match(&txt)).unwrap_or(false);

    json!({
        "exists": true,
        "path": paths.overrides_path.to_string_lossy(),
        "medalDetected": txt.contains("Medal\\"),
        "campaignCrossbows": has(r#"(?m)^Show\s*\r?\n\s*AreaLevel <= 64\s*\r?\n\s*Rarity Rare\s*\r?\n\s*Class == "Crossbows""#),
        "endgameTier4": has(r"(?m)^Show\s*\r?\n\s*AreaLevel >= 65\s*\r?\n\s*UnidentifiedItemTier >= 4"),
        "bossResRings": has(r#"(?m)^Show\s*\r?\n\s*AreaLevel <= 64\s*\r?\n\s*Class == "Rings""#),
        "spiritGear": has(r#"(?m)^Show\s*\r?\n\s*BaseType == "Solar Amulet""#),
        "coopPartner": has(r#"(?m)^Show\s*\r?\n\s*AreaLevel <= 64\s*\r?\n\s*Rarity Rare\s*\r?\n\s*Class == "Daggers""#),
        "squadWeapons": has(r#"(?m)^Show\s*\r?\n\s*AreaLevel <= 64\s*\r?\n\s*Rarity Rare\s*\r?\n\s*Class == "Bows""#),
        "campaignSalvage": has(r"(?m)^Show\s*\r?\n\s*AreaLevel <= 64\s*\r?\n\s*Sockets >= 2")
    })
}

pub fn write_overrides_file(paths: &AppPaths, cfg: &FilterOverrides) -> Result<(), std::io::Error> {
    std::fs::create_dir_all(&paths.poe2_docs_dir)?;

    let mut medal_load_block: Option<String> = None;
    let mut sound2 = "\tPlayAlertSoundPositional 2 240".to_string();
    let mut sound3 = "\tPlayAlertSoundPositional 3 280".to_string();

    if let Ok(old_txt) = std::fs::read_to_string(&paths.overrides_path) {
        if let Ok(re) = Regex::new(r#"(?s)(Show # Medal:[^\r\n]+\r?\n\s*ItemLevel > 100\r?\n\s*CustomAlertSound "Medal\\[^"]+")"#) {
            if let Some(c) = re.captures(&old_txt) {
                medal_load_block = Some(c[1].to_string());
            }
        }
        if let Ok(re) = Regex::new(r#"(CustomAlertSound "Medal\\sound_builtin_2-[^"]+" 240)"#) {
            if let Some(c) = re.captures(&old_txt) {
                sound2 = format!("\t{}", &c[1]);
            }
        }
        if let Ok(re) = Regex::new(r#"(CustomAlertSound "Medal\\sound_builtin_3-[^"]+" 280)"#) {
            if let Some(c) = re.captures(&old_txt) {
                sound3 = format!("\t{}", &c[1]);
            }
        }
    }

    let mut lines: Vec<String> = vec![
        "#===============================================================================================================".into(),
        "# ARC RAIDERS 2.0 - Modular Personal & Co-Op Overrides (Medal-Safe, Managed by ARC Overdrive Companion)".into(),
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
            &sound2,
        ],
    );

    push_block(
        &mut lines,
        "# [2] Endgame Tier 4-5 Unidentified Crossbows & Armour",
        cfg.endgame_tier4,
        &[
            "Show",
            "\tAreaLevel >= 65",
            "\tUnidentifiedItemTier >= 4",
            "\tRarity Rare",
            "\tClass == \"Crossbows\" \"Body Armours\" \"Helmets\" \"Gloves\" \"Boots\"",
            "\tSetFontSize 42",
            "\tSetTextColor 248 243 230 255",
            "\tSetBorderColor 92 224 123 255",
            "\tSetBackgroundColor 22 16 31 250",
            "\tPlayEffect Green",
            "\tMinimapIcon 1 Green Star",
            &sound3,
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
        "# [4] Spirit Solar Amulets (120 Spirit Overdrive Target)",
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

    push_block(
        &mut lines,
        "# [5] Co-Op Partner Shadow Gear (Rare Daggers, Traps, Quarterstaves, Bucklers)",
        cfg.coop_partner,
        &[
            "Show",
            "\tAreaLevel <= 64",
            "\tRarity Rare",
            "\tClass == \"Daggers\" \"Traps\" \"Quarterstaves\" \"Bucklers\"",
            "\tSetFontSize 38",
            "\tSetTextColor 248 243 230 255",
            "\tSetBorderColor 218 52 152 255",
            "\tSetBackgroundColor 22 16 31 240",
            "\tPlayEffect Pink Temp",
            "\tMinimapIcon 2 Pink Triangle",
        ],
    );

    push_block(
        &mut lines,
        "# [6] All-Class Squad Leveling Weapons (Raider Gold)",
        cfg.squad_weapons,
        &[
            "Show",
            "\tAreaLevel <= 64",
            "\tRarity Rare",
            "\tClass == \"Bows\" \"Quivers\" \"Quarterstaves\" \"One Hand Swords\" \"Two Hand Swords\" \"One Hand Maces\" \"Two Hand Maces\" \"Daggers\" \"Spears\" \"Wands\" \"Staves\" \"Sceptres\" \"Foci\"",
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
