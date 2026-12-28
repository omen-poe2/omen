//! Live Character Sync -> Embedded Path of Building 2 Engine
//! Translates live `Client.txt` state + scanned 10-slot gear + `.build` / PoB2 XML
//! into a complete `PobCharacterInput` with exact PoE 2 Act resistance penalties and campaign quest bonuses.

use super::types::*;
use crate::build_loader::load_active_build;
use crate::state::{AppRuntime, LiveState};
use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;
use std::time::{Duration, UNIX_EPOCH};

static SPIRIT_PLUS_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)^\s*(?:\{[^}]*\}\s*)*\+(\d+)(?:\([^)]*\))?\s+to\s+(?:maximum\s+)?spirit\b")
        .unwrap()
});
static SPIRIT_PROP_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)^\s*spirit:\s*(\d+)").unwrap());

// Cached parsed `.build` JSON keyed by `(path, mtime_secs)` so idle 1.2s syncs never re-read/re-parse disk (M3)
static CACHED_BUILD: Lazy<Mutex<Option<(String, u64, Value)>>> = Lazy::new(|| Mutex::new(None));

fn load_active_build_cached(rt: &AppRuntime) -> Option<Value> {
    if !rt.is_arc_merc_profile() {
        return None;
    }
    let custom = rt
        .config
        .read()
        .ok()
        .and_then(|c| c.custom_build_path.clone());
    let candidate = custom
        .map(std::path::PathBuf::from)
        .filter(|p| p.is_file())
        .or_else(|| {
            let p = rt
                .paths
                .build_planner_dir
                .join("ARC_Overdrive_Unified_AutoLevel.build");
            p.is_file().then_some(p)
        })
        .or_else(|| rt.paths.resolve_resource("ARC_Overdrive_Unified_AutoLevel.build"));

    let (key, mtime) = match &candidate {
        Some(p) => {
            let mt = std::fs::metadata(p)
                .ok()
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);
            (p.to_string_lossy().into_owned(), mt)
        }
        None => ("embedded".to_string(), 0),
    };

    if let Ok(guard) = CACHED_BUILD.lock() {
        if let Some((ref ck, cm, ref val)) = *guard {
            if *ck == key && cm == mtime {
                return Some(val.clone());
            }
        }
    }

    let loaded = load_active_build(rt);
    if loaded.get("ok").and_then(|v| v.as_bool()) == Some(true) {
        if let Ok(mut guard) = CACHED_BUILD.lock() {
            *guard = Some((key, mtime, loaded.clone()));
        }
        Some(loaded)
    } else {
        None
    }
}

fn is_campaign_area_code(code_up: &str) -> bool {
    code_up.starts_with("G1_")
        || code_up.starts_with("G2_")
        || code_up.starts_with("G3_")
        || code_up.starts_with("G4_")
        || code_up.starts_with("G5_")
        || code_up.starts_with("G6_")
        || code_up.starts_with("C1_")
        || code_up.starts_with("C2_")
        || code_up.starts_with("C3_")
}

/// Computes exact PoE 2 campaign/endgame Elemental Resistance Penalty (`0` .. `-60`)
/// matching PoB2 `ConfigOptions.lua:43` (`Act 1=0, Act 2=-10, Act 3=-20, Act 4/C1=-30, Act 5/C2=-40, Act 6/C3=-50, Endgame=-60`).
pub fn compute_act_resistance_penalty(live: &LiveState) -> i32 {
    let imp_level = live
        .pob_import
        .as_ref()
        .and_then(|i| i.get("level"))
        .and_then(|v| v.as_i64())
        .unwrap_or(0) as i32;
    let effective_level = imp_level.max(live.character.level);
    compute_act_resistance_penalty_for_level(live, effective_level)
}

fn compute_act_resistance_penalty_for_level(live: &LiveState, effective_level: i32) -> i32 {
    let mut pen: i32 = 0;
    let mut has_act_evidence = false;

    // 1. Authoritative completion achievements from Client.txt
    for ach in &live.achievements_seen {
        let a = ach.as_str();
        if a.eq_ignore_ascii_case("FRAct6Complete") {
            pen = pen.min(-60);
            has_act_evidence = true;
        } else if a.eq_ignore_ascii_case("FRAct5Complete") {
            pen = pen.min(-50);
            has_act_evidence = true;
        } else if a.eq_ignore_ascii_case("FRAct4Complete") {
            pen = pen.min(-40);
            has_act_evidence = true;
        } else if a.eq_ignore_ascii_case("FRAct3Complete") {
            pen = pen.min(-30);
            has_act_evidence = true;
        } else if a.eq_ignore_ascii_case("FRAct2Complete") {
            pen = pen.min(-20);
            has_act_evidence = true;
        } else if a.eq_ignore_ascii_case("FRAct1Complete") {
            pen = pen.min(-10);
            has_act_evidence = true;
        }
    }

    // 2. Area code fallback (C4 fix: C1=-30, C2=-40, C3=-50 matching Act 4/5/6!)
    let mut in_campaign_zone = false;
    for code in [
        live.location.area_code.as_str(),
        live.location.last_combat_area_code.as_str(),
    ] {
        let up = code.to_ascii_uppercase();
        if is_campaign_area_code(&up) {
            in_campaign_zone = true;
            has_act_evidence = true;
        }
        if up.starts_with("G6_") || up.starts_with("C3_") {
            pen = pen.min(-50);
            has_act_evidence = true;
        } else if up.starts_with("G5_") || up.starts_with("C2_") {
            pen = pen.min(-40);
            has_act_evidence = true;
        } else if up.starts_with("G4_") || up.starts_with("C1_") {
            pen = pen.min(-30);
            has_act_evidence = true;
        } else if up.starts_with("G3_") {
            pen = pen.min(-20);
            has_act_evidence = true;
        } else if up.starts_with("G2_") {
            pen = pen.min(-10);
            has_act_evidence = true;
        } else if up.starts_with("MAP") || up.contains("ENDGAME") || up.contains("PINNACLE") {
            pen = pen.min(-60);
            has_act_evidence = true;
        }
    }

    // 3. Endgame map area level fallback -- only when NOT still inside a campaign Act 1-6 / Cruel zone (C4!)
    let area_lvl = live
        .location
        .last_combat_area_level
        .or(live.location.area_level)
        .unwrap_or(0);
    if !in_campaign_zone && area_lvl >= 65 && effective_level >= 62 {
        pen = pen.min(-60);
    } else if !in_campaign_zone && area_lvl == 0 && !has_act_evidence && effective_level >= 65 {
        // Match PoB2 CalcSetup.lua:1005 Endgame default (-60%) when character is Lv 65+
        // with no campaign zone or lower-act achievement evidence.
        pen = pen.min(-60);
    }

    pen.clamp(-60, 0)
}

/// Translates checked / auto-checked permanent PoE 2 campaign quest bonuses into real PoB2 `ModParser` mod lines.
pub fn collect_quest_custom_mods(live: &LiveState) -> Vec<String> {
    let mut ids: BTreeSet<&str> = BTreeSet::new();
    for b in &live.checked_bonuses {
        ids.insert(b.as_str());
    }
    for b in &live.auto_checked_bonuses {
        ids.insert(b.as_str());
    }

    let mut mods = Vec::new();
    for id in ids {
        match id {
            "a1_beira" => mods.push("+10% to Cold Resistance".to_string()),
            "a1_freythorn" => mods.push("+30 to Spirit".to_string()),
            "a1_candle" => mods.push("+20 to maximum Life".to_string()),
            "a2_spires" => mods.push("+10% to Lightning Resistance".to_string()),
            "a3_blackjaw" => mods.push("+10% to Fire Resistance".to_string()),
            "a3_ignagduk" => mods.push("+30 to Spirit".to_string()),
            "a4_kin" => mods.push("+10% to Lightning Resistance".to_string()),
            "a4_navali" => mods.push("5% increased maximum Mana".to_string()),
            "a5_vial" => mods.push("5% increased maximum Life".to_string()),
            "a5_skull" => mods.push("+40 to Spirit".to_string()),
            _ => {}
        }
    }
    mods
}

/// Exact permanent PoE 2 `1.0` campaign quest reward tree node stat lines (`TreeData/1_0/tree.lua` `isQuestReward=true`).
/// Used to prevent double-counting when BOTH native `questRewardNodes` AND legacy synthesized `customMods` exist.
pub fn quest_reward_node_stat_lines(node_id: u32) -> &'static [&'static str] {
    match node_id {
        46213 => &["+30 to Spirit"],                    // Gembloom Skull (Act 1 Freythorn)
        14354 => &["+30 to Spirit"],                    // Gemrot Skull (Act 3 Ignagduk)
        55625 => &["+40 to Spirit"],                    // Gemcrust Skull (Act 5 Blighted Crypt)
        7753 => &["+10 to Spirit"],                     // Uhtred's Boon
        34570 => &["+10% to Cold Resistance"],          // Head of the Winter Wolf (Act 1)
        17386 => &["+20 to maximum Life"],              // Candlemass' Essence (Act 1)
        49308 => &["+10% to Lightning Resistance"],     // Sisters of Garukhan (Act 2)
        49123 => &["+10% to Fire Resistance"],          // The Flame Core (Act 3)
        9654 => &["5% increased maximum Mana"],         // Eye of Hinekora (Act 4)
        48343 => &["5% increased maximum Life"],        // Mysterious Vial (Act 5)
        44745 => &["+5% to all Elemental Resistances"], // Vorana's Boon
        57906 => &["5% increased maximum Life", "5% increased maximum Mana"], // Medved's Boon
        _ => &[],
    }
}

fn quest_reward_node_spirit(node_id: u32) -> i32 {
    match node_id {
        46213 => 30,
        14354 => 30,
        55625 => 40,
        7753 => 10,
        _ => 0,
    }
}

fn is_additive_quest_mod_line(lo: &str) -> bool {
    matches!(
        lo,
        "+30 to spirit"
            | "+40 to spirit"
            | "+10 to spirit"
            | "+10% to cold resistance"
            | "+10% to lightning resistance"
            | "+10% to fire resistance"
            | "+5% to all elemental resistances"
            | "+20 to maximum life"
            | "5% increased maximum life"
            | "5% increased maximum mana"
    )
}

/// Estimates available permanent Spirit (campaign skulls + equipped gear `+N to [maximum] Spirit` + Sceptre `Spirit: N`)
/// so auto-synced Spirit buffs from `.build` are only enabled up to what the character can actually reserve (M4).
/// When authoritative PoE 2 `1.0` `questRewardNodes` are present in `pob_import`, uses those directly and NEVER
/// double-counts them with `checked_bonuses`.
pub fn estimate_available_spirit(live: &LiveState, gear_raw: &BTreeMap<String, String>) -> i32 {
    let mut node_spirit = 0i32;
    let mut has_quest_nodes = false;
    if let Some(qarr) = live
        .pob_import
        .as_ref()
        .and_then(|imp| imp.get("questRewardNodes"))
        .and_then(|v| v.as_array())
    {
        if !qarr.is_empty() {
            has_quest_nodes = true;
            let mut seen = BTreeSet::new();
            for n in qarr {
                if let Some(id) = n
                    .as_u64()
                    .or_else(|| n.as_str().and_then(|s| s.parse::<u64>().ok()))
                {
                    let nid = id as u32;
                    if seen.insert(nid) {
                        node_spirit += quest_reward_node_spirit(nid);
                    }
                }
            }
        }
    }

    let mut checked_spirit = 0i32;
    let has_bonus = |id: &str| {
        live.checked_bonuses.iter().any(|b| b == id)
            || live.auto_checked_bonuses.iter().any(|b| b == id)
    };
    if has_bonus("a1_freythorn") {
        checked_spirit += 30;
    }
    if has_bonus("a3_ignagduk") {
        checked_spirit += 30;
    }
    if has_bonus("a5_skull") {
        checked_spirit += 40;
    }

    let mut spirit = if has_quest_nodes {
        node_spirit
    } else {
        checked_spirit
    };
    for (slot_key, raw) in gear_raw {
        let key_lo = slot_key.trim().to_ascii_lowercase();
        if key_lo.ends_with(" swap") || key_lo.ends_with(" set 3") {
            continue;
        }
        for line in raw.lines() {
            let trimmed = line.trim();
            if trimmed.contains('%') || trimmed.to_ascii_lowercase().contains(" per ") {
                continue;
            }
            if let Some(caps) = SPIRIT_PROP_RE.captures(trimmed) {
                if let Ok(v) = caps[1].parse::<i32>() {
                    spirit += v;
                }
            } else if let Some(caps) = SPIRIT_PLUS_RE.captures(trimmed) {
                if let Ok(v) = caps[1].parse::<i32>() {
                    spirit += v;
                }
            }
        }
    }
    spirit
}

/// Normalizes UI / live_state gear keys into canonical PoB2 slot names while PRESERVING
/// original casing for dynamic PoB2 slots like `"Jewel 26725"` and `"Weapon 1 Swap"` (C5!).
pub fn normalize_gear_slot_key(k: &str) -> String {
    let trimmed = k.trim();
    match trimmed.to_ascii_lowercase().as_str() {
        "weapon" | "weapon1" | "weapon 1" | "mainhand" | "crossbow" | "trap" | "traps"
        | "quarterstaff" | "quarterstaves" | "warstaff" | "warstaves" => "Weapon 1".to_string(),
        "weapon2" | "weapon 2" | "offhand" | "shield" | "tower shield" | "crest shield"
        | "targe" | "quiver" | "focus" | "buckler" => {
            "Weapon 2".to_string()
        }
        "helmet" | "helm" => "Helmet".to_string(),
        "bodyarmour" | "body armour" | "body" | "chest" => "Body Armour".to_string(),
        "gloves" => "Gloves".to_string(),
        "boots" => "Boots".to_string(),
        "amulet" => "Amulet".to_string(),
        "ring" | "ring1" | "ring 1" => "Ring 1".to_string(),
        "ring2" | "ring 2" => "Ring 2".to_string(),
        "ring3" | "ring 3" => "Ring 3".to_string(),
        "belt" => "Belt".to_string(),
        "flask" | "flask1" | "flask 1" => "Flask 1".to_string(),
        "flask2" | "flask 2" => "Flask 2".to_string(),
        "charm" | "charms" | "charm1" | "charm 1" => "Charm 1".to_string(),
        "charm2" | "charm 2" => "Charm 2".to_string(),
        "charm3" | "charm 3" => "Charm 3".to_string(),
        "charm4" | "charm 4" => "Charm 4".to_string(),
        "charm5" | "charm 5" => "Charm 5".to_string(),
        "charm6" | "charm 6" => "Charm 6".to_string(),
        "arm" | "arm1" | "arm 1" | "transcendent arm" => "Arm 1".to_string(),
        "arm2" | "arm 2" => "Arm 2".to_string(),
        "leg" | "leg1" | "leg 1" | "transcendent leg" => "Leg 1".to_string(),
        "leg2" | "leg 2" => "Leg 2".to_string(),
        "prospero's coin" | "prospero's coin 1" | "prosperos coin 1" | "prosperoscoin1"
        | "coin1" | "coin 1" => "Prospero's Coin 1".to_string(),
        "prospero's coin 2" | "prosperos coin 2" | "prosperoscoin2" | "coin2" | "coin 2" => {
            "Prospero's Coin 2".to_string()
        }
        _ => {
            let lo = trimmed.to_ascii_lowercase();
            if let Some(rest) = lo.strip_prefix("jewel") {
                let digits = rest.trim();
                if !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit()) {
                    let has_space = rest.starts_with(char::is_whitespace);
                    let is_node_id = digits.parse::<u32>().map(|n| n > 20).unwrap_or(false);
                    if has_space || is_node_id {
                        return format!("Jewel {}", digits);
                    }
                }
            }
            trimmed.to_string()
        }
    }
}

fn normalize_gem_key(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_ascii_whitespace() && *c != '_' && *c != '-' && *c != '\'')
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// Maps character level to the corresponding PoE 2 1.0 active skill gem level (1..20)
/// matching `Data/Skills/act_int.lua` `levelRequirement` breakpoints.
fn approx_gem_level_for_char_level(char_level: u32) -> u32 {
    const REQ_LEVELS: [u32; 20] = [
        0, 3, 6, 10, 14, 18, 22, 26, 31, 36, 41, 46, 52, 58, 64, 66, 72, 78, 84, 90,
    ];
    let mut gem_lvl = 1u32;
    for (idx, &req) in REQ_LEVELS.iter().enumerate() {
        if char_level >= req {
            gem_lvl = (idx as u32) + 1;
        }
    }
    gem_lvl
}

fn lookup_minion_curve(curve: &[i32; 21], gem_level: u32) -> i32 {
    let idx = gem_level.clamp(1, 21) as usize - 1;
    curve[idx]
}

pub fn spirit_cost_for_skill_id(game_id: &str) -> Option<i32> {
    spirit_cost_for_skill_id_at_level(game_id, 1)
}

/// Level-aware Spirit reservation lookup verified against PoE 2 `1.0` `Data/Skills/*.lua`.
/// Scales Skeletal Minion Spirit costs down cleanly with gem level (Lv 1..21+) instead of hardcoding Lv 1.
pub fn spirit_cost_for_skill_id_at_level(game_id: &str, gem_level: u32) -> Option<i32> {
    let raw_lo = game_id.trim().to_ascii_lowercase();
    let norm = normalize_gem_key(game_id);
    let lvl = if gem_level == 0 { 1 } else { gem_level };

    // Skeletal Minion Spirit curves verified verbatim against PoE 2 1.0 Data/Skills/act_int.lua (Lv 1..21+)
    const BRUTE_CURVE: [i32; 21] = [
        165, 119, 91, 74, 63, 63, 58, 58, 58, 54, 54, 54, 51, 51, 51, 51, 48, 48, 48, 48, 46,
    ];
    const FROST_MAGE_CURVE: [i32; 21] = [
        120, 87, 66, 54, 49, 49, 46, 46, 46, 43, 43, 43, 41, 41, 41, 41, 39, 39, 39, 39, 38,
    ];
    const STORM_MAGE_CURVE: [i32; 21] = [
        120, 87, 66, 54, 49, 49, 45, 45, 45, 42, 42, 42, 40, 40, 40, 40, 39, 39, 39, 39, 38,
    ];
    const ARSONIST_CURVE: [i32; 21] = [
        90, 65, 50, 47, 47, 47, 44, 44, 44, 42, 42, 42, 40, 40, 40, 40, 39, 39, 39, 39, 38,
    ];
    const REAVER_SNIPER_CURVE: [i32; 21] = [
        90, 65, 50, 41, 37, 37, 35, 35, 35, 33, 33, 33, 31, 31, 31, 31, 30, 30, 30, 30, 29,
    ];
    const WARRIOR_CLERIC_CURVE: [i32; 21] = [
        60, 44, 33, 27, 25, 25, 23, 23, 23, 22, 22, 22, 21, 21, 21, 21, 20, 20, 20, 20, 19,
    ];

    if norm.contains("skeletalbrute") || norm.contains("summonskeletalbrutes") {
        return Some(lookup_minion_curve(&BRUTE_CURVE, lvl));
    }
    if norm.contains("skeletalfrostmage") || norm.contains("summonskeletalfrostmages") {
        return Some(lookup_minion_curve(&FROST_MAGE_CURVE, lvl));
    }
    if norm.contains("skeletalstormmage") || norm.contains("summonskeletalstormmages") {
        return Some(lookup_minion_curve(&STORM_MAGE_CURVE, lvl));
    }
    if norm.contains("skeletalarsonist") || norm.contains("summonskeletalarsonists") {
        return Some(lookup_minion_curve(&ARSONIST_CURVE, lvl));
    }
    if norm.contains("skeletalreaver")
        || norm.contains("summonskeletalreavers")
        || norm.contains("skeletalsniper")
        || norm.contains("summonskeletalsnipers")
    {
        return Some(lookup_minion_curve(&REAVER_SNIPER_CURVE, lvl));
    }
    if norm.contains("skeletalcleric")
        || norm.contains("summonskeletalclerics")
        || norm.contains("skeletalwarrior")
        || norm.contains("summonskeletalwarriors")
    {
        return Some(lookup_minion_curve(&WARRIOR_CLERIC_CURVE, lvl));
    }

    // 50-Spirit Bind Spectre ("Spectre: {0}" / SummonSpectrePlayer — verified against Data/Skills/act_int.lua)
    if norm.contains("summonspectre")
        || norm.contains("skillgemspectre")
        || norm.contains("skillgemsummonspectre")
        || norm.contains("bindspectre")
        || norm == "spectre"
        || raw_lo.starts_with("spectre:")
    {
        return Some(50);
    }

    // 100-Spirit persistent buffs & Meta triggers (verified against PoE 2 1.0 Data/Skills/*.lua)
    if norm.contains("castoncrit")
        || norm.contains("castondodge")
        || norm.contains("castonelementalailment")
        || norm.contains("archmage")
        || norm.contains("trinity")
        || norm.contains("rhoamount")
        || norm.contains("eternalrage")
        || norm.contains("deadringer")
    {
        return Some(100);
    }

    // 30-Spirit persistent buffs & Meta triggers (check Cast on Minion Death before generic Cast on!)
    if norm.contains("castonminiondeath")
        || norm.contains("heraldof")
        || norm.contains("winddancer")
        || norm.contains("combatfrenzy")
        || norm.contains("chargeinfusion")
        || norm.contains("chargeregulation")
        || norm.contains("ghostdance")
        || norm.contains("scavengedplating")
        || norm.contains("overwhelmingpresence")
        || norm.contains("attrition")
        || norm.contains("berserk")
        || norm.contains("grimfeast")
        || norm.contains("lingeringillusion")
        || norm.contains("timeofneed")
        || norm.contains("alchemistsboon")
        || norm.contains("arcticarmour")
        || norm.contains("witheringpresence")
        || norm.contains("manaremnants")
        || norm.contains("ragingspirits")
        || norm.contains("siphonelements")
        || norm.contains("convalescence")
        || norm.contains("plaguebearer")
        || norm.contains("barkskin")
        || norm.contains("ironward")
        || norm.contains("magmabarrier")
        || norm.contains("shardscavenger")
        || norm.contains("defiancebanner")
        || norm.contains("dreadbanner")
        || norm.contains("warbanner")
        || norm.contains("trailofcaltrops")
        || norm.contains("barrierinvocation")
        || norm.contains("ravenousswarm")
        || norm.contains("reapersinvocation")
        || norm.contains("jaggededge")
        || norm.contains("scrapcollector")
        || norm.contains("spiritsofsolerai")
        || norm.contains("briarpatch")
        || norm.contains("savagefury")
        || norm.contains("arcaneparry")
        || norm.contains("seethingmetal")
        || norm.contains("explosivetransmutation")
        || norm.contains("leylines")
        || norm.contains("remnantsofkalguur")
        || norm.contains("verisiummanifestation")
    {
        return Some(30);
    }

    // 60-Spirit persistent buffs, Meta triggers & Banner Aura (Enduring Legacy — verified against Data/Skills/*.lua)
    let is_plain_sacrifice = norm == "sacrifice"
        || norm == "sacrificeplayer"
        || norm.ends_with("skillgemsacrifice");
    if norm.contains("enduringlegacy")
        || norm.contains("elementalconflux")
        || is_plain_sacrifice
        || norm.contains("elementalinvocation")
        || norm.contains("feralinvocation")
        || norm.contains("wolfpack")
        || norm.contains("projectedmirage")
        || norm.contains("miragearcher")
        || norm.contains("blasphemy")
        || norm.contains("cloakofdarkness")
        || norm.contains("grimbargain")
        || (norm.contains("blink") && !norm.contains("sand"))
        || (norm.contains("caston")
            && !norm.contains("castonblock")
            && !norm.contains("castoncharm"))
    {
        return Some(60);
    }

    None
}

/// Returns `(flat_spirit, reservation_multiplier)` for PoE 2 1.0 support gems socketed in persistent Spirit buffs.
/// Accounts for BOTH flat Spirit supports (Clarity, Cannibalism, Vitality, Precision, Puppet Master, etc.)
/// AND true Spirit reservation multiplier supports (`Heightened Curse` 1.40x, `Hulking Minions` 1.30x,
/// `Catha's Brilliance` 1.25x, `Find Weakness` / `Ambush` 1.20x, `Dialla's Desire` 0.90x, etc.) that PoB2 CalcDefence.lua:203 misses!
pub fn support_spirit_cost_for_id(game_id_or_name: &str) -> (i32, f64) {
    let lo = game_id_or_name.to_ascii_lowercase();
    let lo_sp = lo.replace(['_', '-'], " ");
    let norm = normalize_gem_key(game_id_or_name);
    let is_tier_two = lo_sp.ends_with(" ii")
        || lo_sp.contains(" ii ")
        || norm.ends_with("two")
        || norm.contains("twoplayer")
        || norm.contains("twosupport")
        || norm.contains("supporttwo")
        || norm.contains("playertwo");

    // Flat Spirit reservation supports (verified against PoE 2 1.0 Data/Skills/sup_*.lua)
    if norm.contains("clarity") {
        return (if is_tier_two { 20 } else { 10 }, 1.0);
    }
    if norm.contains("cannibalism") {
        return (if is_tier_two { 30 } else { 15 }, 1.0);
    }
    if norm.contains("vitality") {
        return (if is_tier_two { 40 } else { 20 }, 1.0);
    }
    if norm.contains("precision") {
        return (if is_tier_two { 20 } else { 10 }, 1.0);
    }
    if norm.contains("herbalism")
        || norm.contains("mysticism")
        || norm.contains("upwelling")
        || norm.contains("puppetmaster")
    {
        return (if is_tier_two { 30 } else { 15 }, 1.0);
    }
    if norm.contains("direstrike") || norm.contains("thornskin") {
        return (if is_tier_two { 40 } else { 20 }, 1.0);
    }
    if norm.contains("warmblooded") || norm.contains("stronghearted") || norm.contains("coolheaded") {
        return (15, 1.0);
    }
    if norm.contains("deadlyherald") {
        return (20, 1.0);
    }
    if norm.contains("seraphsheart") {
        return (45, 1.0);
    }
    if norm.contains("atmosphericmana")
        || norm.contains("arbitersreach")
        || norm.contains("herdeclaration")
        || norm.contains("tangmazusthurible")
    {
        return (30, 1.0);
    }
    if norm.contains("refraction")
        || norm.contains("subjugation")
        || norm.contains("healingrunes")
    {
        return (10, 1.0);
    }

    // Multiplier supports on persistent Spirit buffs (PoE 2 1.0 true Spirit reservation multipliers only;
    // manaMultiplier-only supports like Charge Profusion, Energy Retention, Surprise Attack, and Blind cost 0 Spirit)
    if norm.contains("heightenedcurse") || norm.contains("curseeffect") {
        return (0, 1.40);
    }
    if norm.contains("hulkingminions") {
        return (0, 1.30);
    }
    if norm.contains("cathasbrilliance") {
        return (0, 1.25);
    }
    if norm.contains("findweakness")
        || norm.contains("ambush")
        || norm.contains("khatalsrejuvenation")
    {
        return (0, 1.20);
    }
    if norm.contains("durability") || norm.contains("essenceharvest") {
        return (0, 1.10);
    }
    if norm.contains("diallasdesire") {
        return (0, 0.90);
    }

    (0, 1.0)
}

/// Picks the earliest-mentioned attribute choice in a `.build` passive hover note.
fn infer_attr_choice_from_note(note: &str) -> Option<String> {
    let lo = note.to_ascii_lowercase();
    let candidates = [
        (lo.find("+5 dexterity").or_else(|| lo.find("allocate dexterity")), "Dexterity"),
        (lo.find("+5 strength").or_else(|| lo.find("allocate strength")), "Strength"),
        (
            lo.find("+5 intelligence")
                .or_else(|| lo.find("allocate intelligence")),
            "Intelligence",
        ),
    ];
    candidates
        .into_iter()
        .filter_map(|(pos, name)| pos.map(|p| (p, name)))
        .min_by_key(|&(p, _)| p)
        .map(|(_, name)| name.to_string())
}

/// Verified across all 509 PoE 2 1.0 ascendancy nodes: 100% start with `"ascendancy"` (M5!).
fn is_ascendancy_build_passive(id: &str) -> bool {
    id.to_ascii_lowercase().starts_with("ascendancy")
}

/// Builds a complete, deterministic `PobCharacterInput` from live companion state,
/// active `.build` plan (or full PoB2 import), and optional user combat-config overrides (`None` = smart defaults!).
pub fn build_character_input_from_live(
    live: &LiveState,
    active_build: Option<&Value>,
    user_config: Option<&PobCombatConfig>,
) -> PobCharacterInput {
    // Fallback level to imported PoB2 level when live character hasn't logged in yet (C5)
    let imp_level = live
        .pob_import
        .as_ref()
        .and_then(|i| i.get("level"))
        .and_then(|v| v.as_i64())
        .unwrap_or(0) as i32;
    let effective_level = if live.character.level <= 1 && imp_level > 1 {
        imp_level
    } else {
        live.character.level
    };
    let level = effective_level.clamp(1, 100) as u32;

    // 1. Equipped gear: start with imported PoB2 raw gear (preserving Jewels/Weapon Swaps), overlay live scanned gear
    let mut equipped_gear: BTreeMap<String, String> = BTreeMap::new();
    if let Some(imp) = live.pob_import.as_ref() {
        if let Some(raw_map) = imp.get("equippedGearRaw").and_then(|v| v.as_object()) {
            for (k, v) in raw_map {
                if let Some(raw) = v.as_str() {
                    if !raw.trim().is_empty() {
                        equipped_gear.insert(normalize_gear_slot_key(k), raw.to_string());
                    }
                }
            }
        }
    }
    for (slot_key, item_val) in &live.equipped_gear {
        if let Some(raw) = item_val.get("raw").and_then(|v| v.as_str()) {
            if !raw.trim().is_empty() {
                equipped_gear.insert(normalize_gear_slot_key(slot_key), raw.to_string());
            }
        }
    }
    // 2. Resolve Class & Ascendancy BEFORE deciding whether legacy equipped_xbow fallback applies!
    let mut class_name = live.character.class.trim().to_string();
    let mut ascendancy_name = String::new();
    if let Some(imp) = live.pob_import.as_ref() {
        if let Some(c) = imp.get("className").and_then(|v| v.as_str()) {
            if !c.trim().is_empty() {
                class_name = c.trim().to_string();
            }
        }
        if let Some(a) = imp.get("ascendClassName").and_then(|v| v.as_str()) {
            if !a.trim().is_empty() {
                ascendancy_name = a.trim().to_string();
            }
        }
    }
    if ascendancy_name.is_empty() && live.character.asc_allocated_count > 0 {
        if let Some(b_asc) = active_build
            .and_then(|b| b.get("ascendancy"))
            .and_then(|v| v.as_str())
        {
            if !b_asc.is_empty() {
                ascendancy_name = b_asc.to_string();
            }
        }
    }

    // Never leak stale `equipped_xbow` when class is empty or non-Mercenary!
    let is_merc_effective = (!class_name.is_empty()
        && crate::state::is_merc_family_class(&class_name))
        || (!ascendancy_name.is_empty() && crate::state::is_merc_family_class(&ascendancy_name));
    if !equipped_gear.contains_key("Weapon 1") && (active_build.is_some() || is_merc_effective) {
        if let Some(raw) = live
            .equipped_xbow
            .as_ref()
            .and_then(|v| v.get("raw"))
            .and_then(|v| v.as_str())
        {
            if !raw.trim().is_empty() {
                equipped_gear.insert("Weapon 1".to_string(), raw.to_string());
            }
        }
    }

    // PoB2 Lua requires a non-empty class name to instantiate a tree; pass placeholder ONLY to PoB2 without touching live.character.class
    if class_name.is_empty() {
        class_name = "Mercenary".to_string();
    }

    // 3. Passive Tree Nodes: prefer full PoB2 import numeric IDs; else `.build` stringIds up to allocated_count!
    let mut passive_node_ids: Vec<u32> = Vec::new();
    let mut passive_string_ids: Vec<String> = Vec::new();
    let mut passive_weapon_sets: BTreeMap<String, u32> = BTreeMap::new();
    let mut attribute_overrides: BTreeMap<String, String> = BTreeMap::new();
    let mut passive_string_attr_overrides: BTreeMap<String, String> = BTreeMap::new();
    let mut quest_reward_node_ids: Vec<u32> = Vec::new();
    let mut variant_overrides: BTreeMap<String, u32> = BTreeMap::new();

    if let Some(imp) = live.pob_import.as_ref() {
        if let Some(arr) = imp.get("nodes").and_then(|v| v.as_array()) {
            for n in arr {
                if let Some(id) = n
                    .as_u64()
                    .or_else(|| n.as_str().and_then(|s| s.parse::<u64>().ok()))
                {
                    passive_node_ids.push(id as u32);
                }
            }
        }
        if let Some(qarr) = imp.get("questRewardNodes").and_then(|v| v.as_array()) {
            for n in qarr {
                if let Some(id) = n
                    .as_u64()
                    .or_else(|| n.as_str().and_then(|s| s.parse::<u64>().ok()))
                {
                    quest_reward_node_ids.push(id as u32);
                }
            }
        }
        if let Some(vmap) = imp.get("variantOverrides").and_then(|v| v.as_object()) {
            for (k, v) in vmap {
                if let Some(eff_id) = v.as_u64() {
                    if eff_id > 0 {
                        variant_overrides.insert(k.clone(), eff_id as u32);
                    }
                }
            }
        }
        if let Some(ov) = imp.get("attributeOverrides").and_then(|v| v.as_object()) {
            for (k, v) in ov {
                if let Some(s) = v.as_str() {
                    attribute_overrides.insert(k.clone(), s.to_string());
                }
            }
        }
        if let Some(ws_map) = imp.get("passiveWeaponSets").and_then(|v| v.as_object()) {
            for (k, v) in ws_map {
                if let Some(ws_n) = v.as_u64() {
                    if ws_n == 1 || ws_n == 2 || ws_n == 3 {
                        passive_weapon_sets.insert(k.clone(), ws_n as u32);
                    }
                }
            }
        }
    }

    let has_pob_import_nodes = live
        .pob_import
        .as_ref()
        .and_then(|imp| imp.get("nodes"))
        .and_then(|v| v.as_array())
        .is_some();

    if !has_pob_import_nodes && active_build.is_none() && passive_node_ids.is_empty() {
        // Non-ARC / Freeform profile (no active PoB2 import): NEVER inject Mercenary .build passives,
        // and NEVER union stale `allocated_node_ids` on top of an active PoB2 import!
        for raw_id in &live.character.allocated_node_ids {
            let trimmed = raw_id.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Ok(num_id) = trimmed.parse::<u32>() {
                if !passive_node_ids.contains(&num_id) {
                    passive_node_ids.push(num_id);
                }
            } else if !passive_string_ids.iter().any(|s| s == trimmed) {
                passive_string_ids.push(trimmed.to_string());
            }
        }
        for (k, v) in &live.character.attribute_overrides {
            let kt = k.trim();
            let vt = v.trim();
            if kt.is_empty() || vt.is_empty() {
                continue;
            }
            if kt.parse::<u32>().is_ok() {
                attribute_overrides.insert(kt.to_string(), vt.to_string());
            } else {
                passive_string_attr_overrides.insert(kt.to_string(), vt.to_string());
            }
        }
    } else if !has_pob_import_nodes && passive_node_ids.is_empty() {
        if let Some(build) = active_build {
            if let Some(passives) = build.get("passives").and_then(|v| v.as_array()) {
                let target_regular = live
                    .character
                    .allocated_count
                    .filter(|&c| c > 0)
                    .unwrap_or_else(|| live.character.total_passive_points.max(level as i32 - 1))
                    .max(0) as usize;
                let target_asc = live.character.asc_allocated_count.max(0) as usize;
                let target_ws_each = live.character.weapon_set_points.max(0) as usize;
                let mut reg_taken = 0usize;
                let mut asc_taken = 0usize;
                let mut ws1_taken = 0usize;
                let mut ws2_taken = 0usize;

                let explicit_ids: std::collections::HashSet<&str> = live
                    .character
                    .allocated_node_ids
                    .iter()
                    .map(|s| s.as_str())
                    .collect();
                let use_explicit_regular = !explicit_ids.is_empty();

                for p in passives {
                    let min_l = p.get("minLevel").and_then(|v| v.as_i64()).unwrap_or(1);
                    let max_l = p.get("maxLevel").and_then(|v| v.as_i64()).unwrap_or(100);
                    let ws = p.get("weaponSet").and_then(|v| v.as_i64()).unwrap_or(0);
                    if !use_explicit_regular && ((level as i64) < min_l || (level as i64) > max_l) {
                        continue;
                    }
                    let id = p.get("id").and_then(|v| v.as_str()).unwrap_or("");
                    if id.is_empty() {
                        continue;
                    }
                    let text = p.get("text").and_then(|v| v.as_str()).unwrap_or("");
                    if is_ascendancy_build_passive(id) {
                        if asc_taken >= target_asc {
                            continue;
                        }
                        asc_taken += 1;
                    } else if ws == 1 {
                        if (level as i64) < min_l || (level as i64) > max_l {
                            continue;
                        }
                        // Weapon Set I passive branch (uses weapon set points within regular passive budget)
                        let ws_cap = target_ws_each.max(if level >= 55 { 24 } else { 0 });
                        if ws1_taken >= ws_cap || (!use_explicit_regular && reg_taken >= target_regular) {
                            continue;
                        }
                        ws1_taken += 1;
                        reg_taken += 1;
                        passive_weapon_sets.insert(id.to_string(), 1);
                    } else if ws == 2 {
                        if (level as i64) < min_l || (level as i64) > max_l {
                            continue;
                        }
                        // C2 fix: Weapon Set II node is ONLY free when paired with an already-taken Set I node;
                        // otherwise it must spend from regular budget (zero illegal free passives!).
                        let ws_cap = target_ws_each.max(if level >= 55 { 24 } else { 0 });
                        if ws2_taken >= ws_cap {
                            continue;
                        }
                        if ws2_taken >= ws1_taken {
                            if !use_explicit_regular && reg_taken >= target_regular {
                                continue;
                            }
                            reg_taken += 1;
                        }
                        ws2_taken += 1;
                        passive_weapon_sets.insert(id.to_string(), 2);
                    } else if use_explicit_regular {
                        if !explicit_ids.contains(id) {
                            continue;
                        }
                        reg_taken += 1;
                    } else {
                        if reg_taken >= target_regular {
                            continue;
                        }
                        reg_taken += 1;
                    }
                    passive_string_ids.push(id.to_string());
                    if let Some(attr) = infer_attr_choice_from_note(text) {
                        passive_string_attr_overrides.insert(id.to_string(), attr);
                    }
                }
            }
        }
    }

    // 4. Skills + Supports: priority: user live custom_skills -> imported PoB2 skills -> active `.build` skills!
    let mut skills: Vec<PobSkillGroupInput> = Vec::new();
    if let Some(custom) = live.custom_skills.as_ref().filter(|v| !v.is_empty()) {
        // v5.2.1: strip any legacy auto-injected weapon implicit skills (e.g. duplicate Crossbow Shot)
        skills = custom
            .iter()
            .filter(|g| {
                !(g.gems.len() == 1
                    && crate::pob::is_trivial_default_attack_name(&g.gems[0].name))
            })
            .cloned()
            .collect();
    }
    if skills.is_empty() {
      if let Some(imp) = live.pob_import.as_ref() {
        if let Some(sk_arr) = imp.get("skills").and_then(|v| v.as_array()) {
            let has_explicit_main = sk_arr
                .iter()
                .any(|sg| sg.get("isMain").and_then(|v| v.as_bool()) == Some(true));
            let mut fallback_main_assigned = false;

            for sg in sk_arr {
                let enabled = sg.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true);
                let is_main = sg.get("isMain").and_then(|v| v.as_bool()).unwrap_or(false);
                let include_full = sg
                    .get("includeInFullDPS")
                    .or_else(|| sg.get("includeInFullDps"))
                    .and_then(|v| v.as_bool())
                    .unwrap_or(is_main);
                let label = sg
                    .get("label")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let mut gems = Vec::new();
                if let Some(g_arr) = sg.get("gems").and_then(|v| v.as_array()) {
                    for g in g_arr {
                        let name = g.get("name").and_then(|v| v.as_str()).unwrap_or("");
                        if !name.is_empty() {
                            gems.push(PobGemInput {
                                name: name.to_string(),
                                game_id: None,
                                level: g.get("level").and_then(|v| v.as_u64()).unwrap_or(0) as u32,
                                quality: g.get("quality").and_then(|v| v.as_u64()).unwrap_or(0)
                                    as u32,
                                enabled: g
                                    .get("enabled")
                                    .and_then(|v| v.as_bool())
                                    .unwrap_or(true),
                                count: g
                                    .get("count")
                                    .and_then(|v| v.as_u64())
                                    .map(|n| (n as u32).clamp(1, 30))
                                    .unwrap_or(1),
                                skill_minion: g
                                    .get("skillMinion")
                                    .and_then(|v| v.as_str())
                                    .map(str::trim)
                                    .filter(|s| !s.is_empty())
                                    .map(String::from),
                                skill_minion_skill: g
                                    .get("skillMinionSkill")
                                    .and_then(|v| {
                                        v.as_u64().or_else(|| {
                                            v.as_str().and_then(|s| s.trim().parse::<u64>().ok())
                                        })
                                    })
                                    .filter(|&n| n > 0)
                                    .map(|n| n as u32),
                            });
                        }
                    }
                }
                if !gems.is_empty() {
                    let role = if is_main {
                        "clear".to_string()
                    } else if !has_explicit_main && enabled && !fallback_main_assigned {
                        fallback_main_assigned = true;
                        "clear".to_string()
                    } else {
                        String::new()
                    };
                    skills.push(PobSkillGroupInput {
                        label,
                        role,
                        enabled,
                        include_in_full_dps: include_full,
                        weapon_set: sg.get("weaponSet").and_then(|v| v.as_u64()).unwrap_or(0) as u32,
                        gems,
                    });
                }
            }
        }
      }
    }

    if skills.is_empty() {
        let avail_spirit = estimate_available_spirit(live, &equipped_gear);
        let mut used_spirit = 0i32;
        // Track enabled Spirit groups `(skill_idx, base_spirit_cost)` for Pass 2 support budgeting
        // so an over-budget flat/multiplier support is disabled cleanly instead of bricking the whole buff!
        let mut enabled_spirit_groups: Vec<(usize, i32)> = Vec::new();

        if let Some(build) = active_build {
            if let Some(sk_arr) = build.get("skills").and_then(|v| v.as_array()) {
                let mut clear_assigned = false;
                let mut boss_assigned = false;
                let mut fallback_boss_idx: Option<usize> = None;
                let has_charge_reg_in_build = sk_arr.iter().any(|sk| {
                    let min_l = sk.get("minLevel").and_then(|v| v.as_i64()).unwrap_or(1);
                    let max_l = sk.get("maxLevel").and_then(|v| v.as_i64()).unwrap_or(100);
                    let id = sk.get("id").and_then(|v| v.as_str()).unwrap_or("");
                    (level as i64) >= min_l
                        && (level as i64) <= max_l
                        && id.to_ascii_lowercase().contains("chargeinfusion")
                });
                let has_combat_frenzy_in_build = sk_arr.iter().any(|sk| {
                    let min_l = sk.get("minLevel").and_then(|v| v.as_i64()).unwrap_or(1);
                    let max_l = sk.get("maxLevel").and_then(|v| v.as_i64()).unwrap_or(100);
                    let id = sk.get("id").and_then(|v| v.as_str()).unwrap_or("");
                    (level as i64) >= min_l
                        && (level as i64) <= max_l
                        && id.to_ascii_lowercase().contains("combatfrenzy")
                });
                let mut combat_frenzy_enabled = false;

                for sk in sk_arr {
                    let min_l = sk.get("minLevel").and_then(|v| v.as_i64()).unwrap_or(1);
                    let max_l = sk.get("maxLevel").and_then(|v| v.as_i64()).unwrap_or(100);
                    if (level as i64) < min_l || (level as i64) > max_l {
                        continue;
                    }
                    let sk_id = sk.get("id").and_then(|v| v.as_str()).unwrap_or("");
                    if sk_id.is_empty() {
                        continue;
                    }
                    let lo = sk_id.to_ascii_lowercase();

                    let mut enabled = true;
                    let base_spirit_cost = spirit_cost_for_skill_id_at_level(
                        sk_id,
                        approx_gem_level_for_char_level(level),
                    );
                    if let Some(cost) = base_spirit_cost {
                        // Combat Frenzy + Charge Regulation are an atomic 60-Sp Overdrive pair:
                        // Combat Frenzy gives 0% DPS alone, and Charge Regulation has no Frenzy generator
                        // without Combat Frenzy. Keep BOTH OFF when < 60 Sp pair headroom so 100-Sp characters
                        // stay on Herald + Wind Dancer + Clarity II (+20) + Cannibalism I (+15) = 95/100 Spirit!
                        if has_charge_reg_in_build && lo.contains("combatfrenzy") {
                            if used_spirit + cost + 30 <= avail_spirit {
                                used_spirit += cost;
                                combat_frenzy_enabled = true;
                            } else {
                                enabled = false;
                            }
                        } else if has_combat_frenzy_in_build && lo.contains("chargeinfusion") {
                            if combat_frenzy_enabled && used_spirit + cost <= avail_spirit {
                                used_spirit += cost;
                            } else {
                                enabled = false;
                            }
                        } else if used_spirit + cost <= avail_spirit {
                            used_spirit += cost;
                        } else {
                            enabled = false;
                        }
                    }

                    let mut gems = vec![PobGemInput {
                        name: String::new(),
                        game_id: Some(sk_id.to_string()),
                        level: 0,
                        quality: 0,
                        enabled: true,
                        count: 1,
                        skill_minion: None,
                        skill_minion_skill: None,
                    }];
                    if let Some(sups) = sk.get("supports").and_then(|v| v.as_array()) {
                        for sp in sups {
                            let smin = sp.get("minLevel").and_then(|v| v.as_i64()).unwrap_or(1);
                            let smax = sp.get("maxLevel").and_then(|v| v.as_i64()).unwrap_or(100);
                            if (level as i64) < smin || (level as i64) > smax {
                                continue;
                            }
                            let sp_id = sp.get("id").and_then(|v| v.as_str()).unwrap_or("");
                            if !sp_id.is_empty() {
                                gems.push(PobGemInput {
                                    name: String::new(),
                                    game_id: Some(sp_id.to_string()),
                                    level: 0,
                                    quality: 0,
                                    enabled: true,
                                    count: 1,
                                    skill_minion: None,
                                    skill_minion_skill: None,
                                });
                            }
                        }
                    }

                    // M1 fix + v2.2 pivot: In PoE 2 1.0 Gems.lua, SkillGemShockburstRounds = "Galvanic Rounds" (Main Clear, WS1),
                    // whereas SkillGemGalvanicShards = "Shockburst Shards" (Boss melter, WS2)!
                    // Rapid Shot remains supported as clear fallback if a legacy .build lists it without Galvanic Rounds.
                    let role = if !clear_assigned
                        && (lo.contains("shockburstrounds")
                            || lo.contains("galvanicrounds")
                            || lo.contains("rapidshot"))
                    {
                        clear_assigned = true;
                        "clear"
                    } else if !boss_assigned
                        && (lo.contains("galvanicshards") || lo.contains("shockburstshards"))
                    {
                        boss_assigned = true;
                        "boss"
                    } else if !clear_assigned
                        && base_spirit_cost.is_none()
                        && !lo.contains("emergencyreload")
                        && !lo.contains("frostbomb")
                        && !lo.contains("virtuousbarrier")
                        && !lo.contains("voltaicgrenade")
                        && !lo.contains("shockgrenade")
                        && !lo.contains("voltaicmark")
                        && !lo.contains("mark")
                    {
                        clear_assigned = true;
                        "clear"
                    } else {
                        if (lo.contains("voltaicgrenade") || lo.contains("shockgrenade"))
                            && fallback_boss_idx.is_none()
                        {
                            fallback_boss_idx = Some(skills.len());
                        }
                        "buff"
                    };

                    let has_ws1 = passive_weapon_sets.values().any(|&v| v == 1);
                    let has_ws2 = passive_weapon_sets.values().any(|&v| v == 2);
                    let weapon_set = if role == "clear" && has_ws1 {
                        1
                    } else if role == "boss" && has_ws2 {
                        2
                    } else {
                        0
                    };
                    let idx_pushed = skills.len();
                    if enabled {
                        if let Some(cost) = base_spirit_cost {
                            enabled_spirit_groups.push((idx_pushed, cost));
                        }
                    }
                    skills.push(PobSkillGroupInput {
                        label: String::new(),
                        role: role.to_string(),
                        enabled,
                        include_in_full_dps: role == "clear",
                        weapon_set,
                        gems,
                    });
                }

                // Pass 2 (v6.0 Deliverable 2 + v8.4 fix): Budget flat Spirit supports (Clarity/Cannibalism/Vitality/Precision)
                // AND true Spirit reservation multiplier supports (Hulking Minions 1.30x, Heightened Curse 1.40x)
                // using PoB2's `(base + flat) * mult` formula so over-budget supports are individually disabled.
                for (sk_idx, base_cost) in enabled_spirit_groups {
                    let mut cur_mult = 1.0_f64;
                    let mut cur_flat = 0_i32;
                    let mut cur_group_cost = base_cost;
                    if let Some(group) = skills.get_mut(sk_idx) {
                        for sup in group.gems.iter_mut().skip(1) {
                            let id_or_name = sup
                                .game_id
                                .as_deref()
                                .filter(|s| !s.is_empty())
                                .unwrap_or(sup.name.as_str());
                            let (flat, mult) = support_spirit_cost_for_id(id_or_name);
                            if flat == 0 && (mult - 1.0).abs() < 1e-6 {
                                continue;
                            }
                            let next_mult = cur_mult * mult;
                            let next_flat = cur_flat + flat;
                            let next_group_cost =
                                ((base_cost + next_flat) as f64 * next_mult).round() as i32;
                            let delta = next_group_cost - cur_group_cost;
                            if used_spirit + delta <= avail_spirit {
                                used_spirit += delta;
                                cur_mult = next_mult;
                                cur_flat = next_flat;
                                cur_group_cost = next_group_cost;
                                sup.enabled = true;
                            } else {
                                sup.enabled = false;
                            }
                        }
                    }
                }

                // Fallback to Galvanic Rounds as secondary boss skill only if Shockburst Shards isn't unlocked yet (< Lv 31)
                if !boss_assigned {
                    if let Some(idx) = fallback_boss_idx {
                        skills[idx].role = "boss".to_string();
                    }
                }
            }
        }
    }

    if skills.is_empty() && active_build.is_some() {
        skills.push(PobSkillGroupInput {
            label: "Galvanic Rounds".to_string(),
            role: "clear".to_string(),
            enabled: true,
            include_in_full_dps: true,
            weapon_set: 0,
            gems: vec![PobGemInput {
                name: "Galvanic Rounds".to_string(),
                game_id: None,
                level: 0,
                quality: 0,
                enabled: true,
                count: 1,
                skill_minion: None,
                skill_minion_skill: None,
            }],
        });
    }

    // 5. Combat config: smart defaults when user_config is None; explicit respect (including 0%) when auto_resistance_penalty == false (C2!)
    // When imported PoB2/Character JSON already carries authoritative campaign quest reward nodes (Skulls/Tattoos/Venom Draught),
    // skip legacy custom-mod quest bonuses AND strip overlapping quest stat lines from `pobImport.customMods`
    // so campaign +Spirit/+Res/+Life are NEVER double-counted AND NEVER lost!
    let auto_res_pen =
        compute_act_resistance_penalty_for_level(live, imp_level.max(live.character.level));
    let mut imported_custom_lines: Vec<String> = Vec::new();
    let mut imported_config_inputs: BTreeMap<String, Value> = BTreeMap::new();
    if let Some(imp) = live.pob_import.as_ref() {
        if let Some(cm_val) = imp.get("customMods") {
            let push_raw = |list: &mut Vec<String>, s: &str| {
                for line in s.lines() {
                    let trimmed = line.trim();
                    if !trimmed.is_empty() {
                        list.push(trimmed.to_string());
                    }
                }
            };
            if let Some(cm_str) = cm_val.as_str() {
                push_raw(&mut imported_custom_lines, cm_str);
            } else if let Some(cm_arr) = cm_val.as_array() {
                for entry in cm_arr {
                    if let Some(s) = entry.as_str() {
                        push_raw(&mut imported_custom_lines, s);
                    }
                }
            }
        }
        if let Some(cfg_map) = imp.get("importedConfigInputs").and_then(|v| v.as_object()) {
            for (k, v) in cfg_map {
                let key = k.trim();
                if !key.is_empty() && !v.is_null() {
                    imported_config_inputs.insert(key.to_string(), v.clone());
                }
            }
        }
    }

    let mut custom_mods: Vec<String> = Vec::new();
    let mut covered_quest_counts_base: BTreeMap<String, usize> = BTreeMap::new();
    if !quest_reward_node_ids.is_empty() {
        let mut seen_qnodes: BTreeSet<u32> = BTreeSet::new();
        for &nid in &quest_reward_node_ids {
            if seen_qnodes.insert(nid) {
                for &stat in quest_reward_node_stat_lines(nid) {
                    *covered_quest_counts_base
                        .entry(stat.to_ascii_lowercase())
                        .or_insert(0) += 1;
                }
            }
        }
        let mut covered_quest_counts = covered_quest_counts_base.clone();
        for line in imported_custom_lines {
            let lo = line.to_ascii_lowercase();
            if let Some(rem) = covered_quest_counts.get_mut(&lo) {
                if *rem > 0 {
                    *rem -= 1;
                    continue;
                }
            }
            if is_additive_quest_mod_line(&lo)
                || !custom_mods.iter().any(|m| m.eq_ignore_ascii_case(&line))
            {
                custom_mods.push(line);
            }
        }
    } else {
        let quest_lines = collect_quest_custom_mods(live);
        let mut present_quest_counts: BTreeMap<String, usize> = BTreeMap::new();
        for q in quest_lines {
            let lo = q.to_ascii_lowercase();
            *present_quest_counts.entry(lo).or_insert(0) += 1;
            custom_mods.push(q);
        }
        let mut imp_quest_seen: BTreeMap<String, usize> = BTreeMap::new();
        for line in imported_custom_lines {
            let lo = line.to_ascii_lowercase();
            if is_additive_quest_mod_line(&lo) {
                let seen_i = imp_quest_seen.entry(lo.clone()).or_insert(0);
                *seen_i += 1;
                let have_q = present_quest_counts.get(&lo).copied().unwrap_or(0);
                if *seen_i > have_q {
                    custom_mods.push(line);
                }
            } else if !custom_mods.iter().any(|m| m.eq_ignore_ascii_case(&line)) {
                custom_mods.push(line);
            }
        }
    }
    let area_lvl = live
        .location
        .last_combat_area_level
        .or(live.location.area_level)
        .filter(|&l| l > 0)
        .map(|l| l as u32);

    let cfg = if let Some(u) = user_config {
        let mut c = u.clone();
        if c.auto_resistance_penalty {
            c.resistance_penalty = auto_res_pen;
        }
        let mut already_counts: BTreeMap<String, usize> = BTreeMap::new();
        for existing in &custom_mods {
            *already_counts
                .entry(existing.to_ascii_lowercase())
                .or_insert(0) += 1;
        }
        let mut user_covered_rem = covered_quest_counts_base;
        let mut user_additive_seen: BTreeMap<String, usize> = BTreeMap::new();
        for extra in &u.custom_mods {
            for line in extra.lines() {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                let lo = trimmed.to_ascii_lowercase();
                if !quest_reward_node_ids.is_empty() {
                    if let Some(rem) = user_covered_rem.get_mut(&lo) {
                        if *rem > 0 {
                            *rem -= 1;
                            continue;
                        }
                    }
                }
                if is_additive_quest_mod_line(&lo) {
                    let seen_u = user_additive_seen.entry(lo.clone()).or_insert(0);
                    *seen_u += 1;
                    let have_existing = already_counts.get(&lo).copied().unwrap_or(0);
                    if *seen_u > have_existing {
                        custom_mods.push(trimmed.to_string());
                    }
                } else if !custom_mods.iter().any(|m| m.eq_ignore_ascii_case(trimmed)) {
                    custom_mods.push(trimmed.to_string());
                }
            }
        }
        c.custom_mods = custom_mods;
        for (k, v) in &u.imported_config_inputs {
            if !k.trim().is_empty() && !v.is_null() {
                imported_config_inputs.insert(k.clone(), v.clone());
            }
        }
        c.imported_config_inputs = imported_config_inputs;
        if c.enemy_level.is_none() {
            c.enemy_level = area_lvl;
        }
        c
    } else {
        let imp_bool = |k: &str| -> Option<bool> {
            imported_config_inputs.get(k).and_then(|v| {
                v.as_bool().or_else(|| match v.as_str() {
                    Some("true") => Some(true),
                    Some("false") => Some(false),
                    _ => None,
                })
            })
        };
        let imp_u32 = |k: &str| -> Option<u32> {
            imported_config_inputs
                .get(k)
                .and_then(|v| {
                    v.as_u64()
                        .or_else(|| v.as_f64().filter(|f| *f >= 0.0).map(|f| f.floor() as u64))
                        .or_else(|| v.as_str().and_then(|s| s.trim().parse::<u64>().ok()))
                })
                .map(|n| n as u32)
        };
        let imp_i32 = |k: &str| -> Option<i32> {
            imported_config_inputs
                .get(k)
                .and_then(|v| {
                    v.as_i64()
                        .or_else(|| v.as_f64().map(|f| f.round() as i64))
                        .or_else(|| v.as_str().and_then(|s| s.trim().parse::<i64>().ok()))
                })
                .map(|n| n as i32)
        };
        let imp_str = |k: &str| -> Option<&str> {
            imported_config_inputs
                .get(k)
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
        };

        let (resistance_penalty, auto_resistance_penalty) = match imp_i32("resistancePenalty") {
            Some(rp) => (rp.clamp(-60, 0), false),
            None => (auto_res_pen, true),
        };
        let enemy_is_boss = match imp_str("enemyIsBoss") {
            Some(b) => b.to_string(),
            None => {
                if level >= 80 {
                    "Boss".to_string()
                } else {
                    "None".to_string()
                }
            }
        };
        let enemy_level = imp_u32("enemyLevel")
            .filter(|&n| n > 0)
            .map(|n| n.clamp(1, 100))
            .or(area_lvl);
        let enemy_distance = imp_u32("enemyDistance")
            .map(|n| n.clamp(0, 200))
            .unwrap_or(40);
        let default_leeching = equipped_gear.values().any(|raw| {
            let lo = raw.to_ascii_lowercase();
            lo.contains("as life") && (lo.contains("leech") || lo.contains("leeched"))
        });
        let default_blinded = equipped_gear
            .get("Body Armour")
            .map(|r| r.contains("Blinded"))
            .unwrap_or(false);

        PobCombatConfig {
            resistance_penalty,
            auto_resistance_penalty,
            enemy_is_boss,
            enemy_level,
            enemy_distance,
            full_mana: imp_bool("conditionFullMana").unwrap_or(false),
            onslaught: imp_bool("buffOnslaught").unwrap_or(false),
            leeching: imp_bool("conditionLeeching").unwrap_or(default_leeching),
            enemy_shocked: imp_bool("conditionEnemyShocked").unwrap_or(false),
            enemy_blinded: imp_bool("conditionEnemyBlinded").unwrap_or(default_blinded),
            moving: imp_bool("conditionMoving").unwrap_or(false),
            use_frenzy_charges: imp_bool("useFrenzyCharges").unwrap_or(false),
            frenzy_charges: imp_u32("overrideFrenzyCharges").filter(|&n| n > 0),
            use_power_charges: imp_bool("usePowerCharges").unwrap_or(false),
            power_charges: imp_u32("overridePowerCharges").filter(|&n| n > 0),
            use_endurance_charges: imp_bool("useEnduranceCharges").unwrap_or(false),
            endurance_charges: imp_u32("overrideEnduranceCharges").filter(|&n| n > 0),
            rage: imp_u32("multiplierRage").filter(|&n| n > 0),
            shock_effect: imp_u32("conditionShockEffect").filter(|&n| n > 0),
            enemy_fire_exposure: imp_bool("conditionEnemyFireExposure").unwrap_or(false),
            enemy_cold_exposure: imp_bool("conditionEnemyColdExposure").unwrap_or(false),
            enemy_lightning_exposure: imp_bool("conditionEnemyLightningExposure").unwrap_or(false),
            enemy_armour_broken: imp_bool("conditionEnemyArmourBroken").unwrap_or(false),
            tailwind_stacks: imp_u32("multiplierTailwind").filter(|&n| n > 0),
            arcane_surge: imp_bool("buffArcaneSurge").unwrap_or(false),
            custom_mods,
            imported_config_inputs,
        }
    };

    PobCharacterInput {
        class_name,
        ascendancy_name,
        level,
        passive_node_ids,
        passive_string_ids,
        passive_weapon_sets,
        attribute_overrides,
        passive_string_attr_overrides,
        quest_reward_node_ids,
        variant_overrides,
        equipped_gear,
        skills,
        config: cfg,
    }
}

/// Formats a concise, real PoB2 survival/bottleneck weakness banner for the HUD overlay (ZERO ilvl nonsense!).
pub fn format_pob_weakness_note(sheet: &PobCharacterSheet) -> String {
    let m = &sheet.metrics;
    let mut issues: Vec<String> = Vec::new();
    let res_target = if sheet.level >= 65 { 75 } else { 45 };

    let mut uncapped: Vec<(&str, i64)> = Vec::new();
    if m.fire_res < res_target {
        uncapped.push(("Fire", m.fire_res));
    }
    if m.cold_res < res_target {
        uncapped.push(("Cold", m.cold_res));
    }
    if m.light_res < res_target {
        uncapped.push(("Light", m.light_res));
    }
    uncapped.sort_by_key(|&(_, v)| v);
    if let Some((elem, val)) = uncapped.first() {
        issues.push(format!(
            "Lowest Res: {} {}% ({} Max Hit: {})",
            elem, val, m.worst_max_hit_type, m.worst_max_hit
        ));
    } else if m.worst_max_hit > 0 {
        issues.push(format!(
            "Bottleneck: {} Max Hit {} (eHP {:.0})",
            m.worst_max_hit_type, m.worst_max_hit, m.total_ehp
        ));
    }

    if m.hit_chance > 0.0 && m.hit_chance < 95.0 {
        issues.push(format!("Hit Chance {:.0}% (need Accuracy)", m.hit_chance));
    }

    if m.spirit_unreserved_strict < 0 || m.spirit_unreserved < 0 {
        if let Some(ref warn) = m.spirit_headroom_warning {
            issues.push(warn.clone());
        } else {
            let unres = m.spirit_unreserved_strict.min(m.spirit_unreserved);
            issues.push(format!("Spirit Overcap ({} unreserved)", unres));
        }
    }

    if m.mana_cost_per_sec > 0.0 && m.boss_mana_recovery < m.mana_cost_per_sec * 0.85 {
        issues.push(format!(
            "Boss Mana Starvation: {:.0}/s burn vs {:.0}/s recovery (slot Efficiency / Mana Regen / Mana Leech)",
            m.mana_cost_per_sec, m.boss_mana_recovery
        ));
    }

    issues.join(" · ")
}

/// Synchronizes current `AppRuntime` live state into the warm embedded PoB2 engine,
/// short-circuiting write locks & disk writes on idle ticks when `state_hash` is unchanged (M3).
pub fn sync_live_to_pob(rt: &AppRuntime, force: bool) -> Result<PobCharacterSheet, String> {
    let st_before = rt.pob_engine.status();
    if !st_before.ready {
        return Err("PoB2 engine is still booting".to_string());
    }
    let live_snapshot = rt
        .live
        .read()
        .map_err(|_| "live lock poisoned".to_string())?
        .clone();
    let user_cfg = rt.pob_config.read().ok().and_then(|g| g.clone());
    // Phase 0 Leak #1 fix: strictly gate ARC Mercenary .build injection on `is_arc_merc_profile()`.
    let active_build = if rt.is_arc_merc_profile() {
        load_active_build_cached(rt)
    } else {
        None
    };

    let input = build_character_input_from_live(&live_snapshot, active_build.as_ref(), user_cfg.as_ref());
    let sheet = rt
        .pob_engine
        .sync_character(input, force, Duration::from_secs(15))?;

    let st_after = rt.pob_engine.status();
    let has_persisted_calc = live_snapshot.pob_calc.is_some();

    // Short-circuit live/hud write locks + save_live_state when worker state_hash did not change (M3)
    if !force && has_persisted_calc && st_before.state_hash == st_after.state_hash {
        return Ok(sheet);
    }

    let weakness = format_pob_weakness_note(&sheet);
    if let Ok(mut live) = rt.live.write() {
        live.pob_calc = Some(sheet.clone());
        // Persist user's explicit config override only (keep None if still on smart defaults!)
        live.pob_config = user_cfg;
    }
    if let Ok(mut hud) = rt.hud.write() {
        if !weakness.is_empty() {
            hud.weakness_note = weakness;
        }
    }
    rt.save_live_state(false);
    Ok(sheet)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pob_engine::PoBEngineHandle;
    use serde_json::json;

    fn load_embedded_build_parsed() -> Value {
        let raw: Value = serde_json::from_str(include_str!(
            "../../resources/ARC_Overdrive_Unified_AutoLevel.build"
        ))
        .expect("embedded .build must be valid JSON");

        let mut passives = Vec::new();
        if let Some(arr) = raw["passives"].as_array() {
            for (i, p) in arr.iter().enumerate() {
                passives.push(json!({
                    "index": i + 1,
                    "id": p["id"].as_str().unwrap_or(""),
                    "weaponSet": p["weapon_set"].as_i64().unwrap_or(0),
                    "minLevel": p["level_interval"][0].as_i64().unwrap_or(1),
                    "maxLevel": p["level_interval"][1].as_i64().unwrap_or(100),
                    "text": p["additional_text"].as_str().unwrap_or(""),
                }));
            }
        }
        let mut skills = Vec::new();
        if let Some(arr) = raw["skills"].as_array() {
            for sk in arr {
                let mut sups = Vec::new();
                if let Some(sa) = sk["support_skills"].as_array() {
                    for sp in sa {
                        sups.push(json!({
                            "id": sp["id"].as_str().unwrap_or(""),
                            "minLevel": sp["level_interval"][0].as_i64().unwrap_or(1),
                            "maxLevel": sp["level_interval"][1].as_i64().unwrap_or(100),
                            "text": sp["additional_text"].as_str().unwrap_or(""),
                        }));
                    }
                }
                skills.push(json!({
                    "id": sk["id"].as_str().unwrap_or(""),
                    "minLevel": sk["level_interval"][0].as_i64().unwrap_or(1),
                    "maxLevel": sk["level_interval"][1].as_i64().unwrap_or(100),
                    "text": sk["additional_text"].as_str().unwrap_or(""),
                    "supports": sups,
                }));
            }
        }
        json!({
            "ok": true,
            "ascendancy": raw["ascendancy"].as_str().unwrap_or(""),
            "passives": passives,
            "skills": skills
        })
    }

    fn cnvert_lv39_live_state() -> LiveState {
        let mut live = LiveState::default();
        live.character.name = "Cnvert".to_string();
        live.character.class = "Gemling Legionnaire".to_string();
        live.character.level = 39;
        live.character.quest_passive_points = 10;
        live.character.total_passive_points = 48;
        live.character.allocated_count = Some(47);
        live.character.asc_allocated_count = 4;
        live.location.zone = "Ziggurat Encampment".to_string();
        live.location.area_code = "G3_town".to_string();
        live.location.area_level = Some(44);
        live.location.last_combat_zone = "Foreboding Village".to_string();
        live.location.last_combat_area_level = Some(44);
        live.achievements_seen = vec![
            "FRGemSkull1".into(),
            "FRAct1Complete".into(),
            "FRAscend1".into(),
            "FRAbyssHubEntered".into(),
            "FRAct2Complete".into(),
            "FRAscend2".into(),
        ];
        live.checked_bonuses = vec![
            "a1_crowbell".into(),
            "a1_freythorn".into(),
            "a1_lute".into(),
            "a1_beira".into(),
            "a1_candle".into(),
            "a2_kabala".into(),
            "a2_asc1".into(),
            "a2_letter".into(),
            "a2_spires".into(),
        ];

        let gear_entries: &[(&str, &str)] = &[
            ("Weapon", "Item Class: Crossbows\r\nRarity: Rare\r\nVictory Core\r\nDyad Crossbow\r\n--------\r\nQuality: +20% (augmented)\r\nPhysical Damage: 21-82 (augmented)\r\nElemental Damage: 13-21 (cold), 3-34 (lightning)\r\nCritical Hit Chance: 5.00%\r\nAttacks per Second: 1.55\r\nReload Time: 0.80\r\n--------\r\nRequires: Level 20, 20 (augmented) Str, 20 (augmented) Dex\r\n--------\r\nSockets: S S \r\n--------\r\nItem Level: 22\r\n--------\r\n28% increased Physical Damage (rune)\r\n--------\r\n{ Implicit Modifier }\nRain Skills fire an additional Projectile\r\n--------\r\n{ Prefix Modifier \"Heavy\" (Tier: 8) — Damage, Physical, Attack }\n47(40-49)% increased Physical Damage\r\n{ Prefix Modifier \"Icy\" (Tier: 8) — Damage, Elemental, Cold, Attack }\nAdds 13(9-13) to 21(14-22) Cold Damage\r\n{ Prefix Modifier \"Snapping\" (Tier: 8) — Damage, Elemental, Lightning, Attack }\nAdds 3(1-3) to 34(28-40) Lightning Damage\r\n{ Suffix Modifier \"of Rejuvenation\" (Tier: 4) — Life, Attack }\nGrants 2 Life per Enemy Hit\r\n{ Desecrated Suffix Modifier \"of the Parched\" (Tier: 4) — Mana, Physical, Attack }\nLeeches 5.63(5-5.9)% of Physical Damage as Mana\r\n{ Suffix Modifier \"of the Brute\" (Tier: 8) — Attribute }\n+7(5-8) to Strength\r\n"),
            ("Gloves", "Item Class: Gloves\r\nRarity: Rare\r\nFate Palm\r\nSombre Gloves\r\n--------\r\nEnergy Shield: 34 (augmented)\r\n--------\r\nRequires: Level 16, 16 (augmented) Int\r\n--------\r\nItem Level: 24\r\n--------\r\n{ Prefix Modifier \"Glimmering\" (Tier: 6) — Energy Shield }\n+19(18-24) to maximum Energy Shield\r\n{ Suffix Modifier \"of the Salamander\" (Tier: 7) — Elemental, Fire, Resistance }\n+12(11-15)% to Fire Resistance\r\n{ Suffix Modifier \"of the Locust\" (Tier: 4) — Life, Physical, Attack }\nLeech 6.46(6-6.9)% of Physical Attack Damage as Life\r\n{ Suffix Modifier \"of Osmosis\" (Tier: 7) — Mana }\nGain 5(4-5) Mana per enemy killed\r\n"),
            ("Ring1", "Item Class: Rings\r\nRarity: Unique\r\nBlistering Bond\r\nRuby Ring\r\n--------\r\nRequires: Level 8\r\n--------\r\nItem Level: 60\r\n--------\r\n{ Implicit Modifier — Elemental, Fire, Resistance }\n+24(20-30)% to Fire Resistance\r\n--------\r\n{ Unique Modifier — Life }\n+40(30-50) to maximum Life\r\n{ Unique Modifier — Elemental, Fire, Resistance }\n+24(20-30)% to Fire Resistance\r\n{ Unique Modifier — Elemental, Cold, Resistance }\n-15% to Cold Resistance\r\n"),
            ("Ring2", "Item Class: Rings\r\nRarity: Unique\r\nDeath Rush\r\nEmerald Ring\r\n--------\r\nRequires: Level 26\r\n--------\r\nItem Level: 80\r\n--------\r\n{ Implicit Modifier — Attack }\n+121(120-160) to Accuracy Rating\r\n--------\r\n{ Unique Modifier — Attack }\n+117(75-125) to Accuracy Rating\r\n{ Unique Modifier — Evasion }\n+119(75-125) to Evasion Rating\r\n{ Unique Modifier — Life, Physical, Attack }\nLeech 5% of Physical Attack Damage as Life\r\n{ Unique Modifier }\nYou gain Onslaught for 4 seconds on Kill\r\n"),
            ("Amulet", "Item Class: Amulets\r\nRarity: Unique\r\nRondel of Fragility\r\nLunar Amulet\r\n--------\r\nRequires: Level 14\r\n--------\r\nItem Level: 44\r\n--------\r\n{ Implicit Modifier — Energy Shield }\n+28(20-30) to maximum Energy Shield\r\n--------\r\nGrants Skill: Level 10 Empower Medallion (Max Level 11)\r\n--------\r\n{ Unique Modifier — Speed }\n10% increased Skill Speed\r\n{ Unique Modifier — Critical }\n14(12-15)% increased Critical Hit Chance\r\n{ Unique Modifier — Elemental, Fire, Cold, Lightning, Resistance }\n-10% to all Elemental Resistances\r\n{ Unique Modifier — Damage }\n30(20-30)% increased Damage\r\n"),
            ("BodyArmour", "Item Class: Body Armours\r\nRarity: Unique\r\nGloomform\r\nWaxed Jacket\r\n--------\r\nEvasion Rating: 131 (augmented)\r\nEnergy Shield: 62 (augmented)\r\n--------\r\nRequires: Level 11, 12 (augmented) Dex, 12 (augmented) Int\r\n--------\r\nItem Level: 72\r\n--------\r\n{ Unique Modifier — Evasion, Energy Shield }\n147(100-150)% increased Evasion and Energy Shield\r\n{ Unique Modifier — Attribute }\n+19(10-20) to Dexterity\r\n{ Unique Modifier — Elemental, Fire, Resistance }\n+11(10-15)% to Fire Resistance\r\n{ Unique Modifier }\n20% reduced Light Radius\r\n{ Unique Modifier }\nEvasion Rating is doubled while Sprinting\r\n{ Unique Modifier }\nEnemies in your Presence are Blinded\r\n"),
            ("Helmet", "Item Class: Helmets\r\nRarity: Rare\r\nBlood Halo\r\nHooded Mask\r\n--------\r\nEvasion Rating: 56 (augmented)\r\nEnergy Shield: 23 (augmented)\r\n--------\r\nRequires: Level 16, 14 (augmented) Dex, 14 (augmented) Int\r\n--------\r\nItem Level: 22\r\n--------\r\n{ Prefix Modifier \"Shadowy\" (Tier: 7) — Evasion, Energy Shield }\n21(15-26)% increased Evasion and Energy Shield\r\n{ Suffix Modifier \"of Havoc\" (Tier: 4) — Critical }\n17(15-19)% increased Critical Hit Chance\r\n{ Suffix Modifier \"of the Whelpling\" (Tier: 8) — Elemental, Fire, Resistance }\n+7(6-10)% to Fire Resistance\r\n{ Suffix Modifier \"of the Squall\" (Tier: 7) — Elemental, Lightning, Resistance }\n+12(11-15)% to Lightning Resistance\r\n"),
            ("Boots", "Item Class: Boots\r\nRarity: Unique\r\nGamblesprint\r\nEmbossed Boots\r\n--------\r\nEvasion Rating: 141 (augmented)\r\n--------\r\nRequires: Level 16, 21 (augmented) Dex\r\n--------\r\nItem Level: 79\r\n--------\r\n{ Unique Modifier — Evasion }\n124(100-140)% increased Evasion Rating\r\n{ Unique Modifier }\n14(10-15)% increased Rarity of Items found\r\n{ Unique Modifier — Attribute }\n+10(10-15) to Dexterity\r\n{ Unique Modifier — Elemental, Lightning, Resistance }\n+25(15-25)% to Lightning Resistance\r\n{ Unique Modifier }\nGain 0% to 40% increased Movement Speed at random when Hit, until Hit again\r\n"),
            ("Belt", "Item Class: Belts\r\nRarity: Unique\r\nMidnight Braid\r\nLinen Belt\r\n--------\r\nItem Level: 44\r\n--------\r\n{ Implicit Modifier — Mana }\n33(30-40)% increased Mana Recovery from Flasks\r\n{ Implicit Modifier — Charm }\nHas 1(1-2) Charm Slot\r\n--------\r\n{ Unique Modifier — Mana }\n+49(30-50) to maximum Mana\r\n{ Unique Modifier — Elemental, Fire, Cold, Lightning, Resistance }\n+15(10-15)% to all Elemental Resistances\r\n{ Unique Modifier — Life, Mana }\n50% of Damage taken Recouped as Mana\r\n"),
        ];
        for (slot, raw) in gear_entries {
            live.equipped_gear
                .insert((*slot).to_string(), json!({ "slot": slot, "raw": raw }));
        }
        live
    }

    #[test]
    fn gate3_regression_checks_c2_c4_c5_m1_m4() {
        // C4: Cruel C1/C2/C3 and Act 6 G6_ exact penalties
        for (code, lvl, area_lvl, expected) in [
            ("G1_town", 5, 5, 0),
            ("G2_town", 20, 20, -10),
            ("G3_town", 35, 35, -20),
            ("C1_1", 45, 45, -30),
            ("C2_1", 52, 52, -40),
            ("C3_1", 60, 60, -50),
            ("G6_1", 64, 65, -50), // Still in Act 6 -> MUST NOT prematurely hit -60!
            ("Map_T1", 66, 65, -60),
        ] {
            let mut l = LiveState::default();
            l.character.level = lvl;
            l.location.area_code = code.to_string();
            l.location.area_level = Some(area_lvl);
            assert_eq!(
                compute_act_resistance_penalty(&l),
                expected,
                "C4 penalty mismatch for {code}"
            );
        }

        // C2: Explicit resistance_penalty = 0 override with auto_resistance_penalty = false MUST NOT be overwritten!
        let live = cnvert_lv39_live_state();
        let explicit_zero = PobCombatConfig {
            resistance_penalty: 0,
            auto_resistance_penalty: false,
            ..Default::default()
        };
        let inp_override = build_character_input_from_live(&live, None, Some(&explicit_zero));
        assert_eq!(
            inp_override.config.resistance_penalty, 0,
            "C2: Explicit 0% resistance penalty override must be honored"
        );

        // C5: Original casing preserved for dynamic PoB2 slots + plural "Charms" + PR #2844 subtypes mapped
        assert_eq!(normalize_gear_slot_key("Jewel 26725"), "Jewel 26725");
        assert_eq!(normalize_gear_slot_key("Weapon 1 Swap"), "Weapon 1 Swap");
        assert_eq!(normalize_gear_slot_key("Charms"), "Charm 1");
        assert_eq!(normalize_gear_slot_key("Tower Shield"), "Weapon 2");
        assert_eq!(normalize_gear_slot_key("Crest Shield"), "Weapon 2");
        assert_eq!(normalize_gear_slot_key("Targe"), "Weapon 2");
        assert_eq!(normalize_gear_slot_key("Quarterstaff"), "Weapon 1");

        // M4: Spirit estimation handles Sceptre "Spirit: 100", "+45 to maximum Spirit", and "{crafted}+40 to Spirit"
        // AND skips Swap / Set 3 slots so mirrored weapon sets never double-count Spirit!
        let mut gear = BTreeMap::new();
        gear.insert(
            "Weapon 2".to_string(),
            "Spirit: 100 (augmented)\n{crafted}+40 to Spirit\n+45(30-50) to maximum Spirit\n10% increased Spirit"
                .to_string(),
        );
        gear.insert(
            "Weapon 2 Swap".to_string(),
            "Spirit: 100 (augmented)\n+40 to Spirit".to_string(),
        );
        gear.insert(
            "Weapon 1 Set 3".to_string(),
            "Spirit: 120".to_string(),
        );
        let sp = estimate_available_spirit(&LiveState::default(), &gear);
        assert_eq!(sp, 185, "M4: 100 + 40 + 45 = 185 Spirit (ignoring % line, Swap, and Set 3)");

        // Endgame Lv 65+ imported build with no campaign zone/achievement evidence defaults to -60% res penalty
        let mut eg_imp_live = LiveState::default();
        eg_imp_live.character.level = 1;
        eg_imp_live.pob_import = Some(json!({ "level": 85, "className": "Witch", "nodes": ["100"] }));
        assert_eq!(
            compute_act_resistance_penalty(&eg_imp_live),
            -60,
            "Lv 85 imported build with no campaign zone must default to -60% penalty"
        );
        // With lower-act achievement evidence (Act 3 complete), do NOT force -60%
        eg_imp_live.achievements_seen = vec!["FRAct3Complete".to_string()];
        assert_eq!(
            compute_act_resistance_penalty(&eg_imp_live),
            -30,
            "Lower-act achievement evidence must stay at -30%"
        );
    }

    #[test]
    fn golden_parity_cnvert_lv39_and_endgame_lv85_zero_ilvl_bias() {
        let handle = PoBEngineHandle::spawn(None);
        handle
            .wait_until_ready(Duration::from_secs(30))
            .expect("PoB2 engine must boot");

        let build = load_embedded_build_parsed();
        let live = cnvert_lv39_live_state();

        // 1. Verify exact Act 3 penalty & campaign quest bonus translation
        assert_eq!(compute_act_resistance_penalty(&live), -20);
        let qmods = collect_quest_custom_mods(&live);
        assert!(qmods.contains(&"+10% to Cold Resistance".to_string()));
        assert!(qmods.contains(&"+10% to Lightning Resistance".to_string()));
        assert!(qmods.contains(&"+20 to maximum Life".to_string()));
        assert!(qmods.contains(&"+30 to Spirit".to_string()));

        // 2. Sync live Cnvert Lv 39 WITH real .build passives (47+4) + real .build skills + real Ctrl+Alt+C gear!
        let input = build_character_input_from_live(&live, Some(&build), None);
        assert!(input.passive_string_ids.len() >= 40);
        let sheet = handle
            .sync_character(input, true, Duration::from_secs(15))
            .expect("Cnvert Lv 39 live sync must succeed");

        println!(
            "GOLDEN #1 Cnvert Lv 39 (passives={}+{} asc): Clear {} = {:.1} DPS (speed {:.2}/s, reload {:.2}s, hit {:.1}%) | Boss {:?} = {:?} DPS | Life={} ES={} Spirit={} | Res F/C/L={}/{}/{} | WorstMaxHit={} ({}) | EHP={:.1} | Weakness='{}'",
            sheet.allocated_passives,
            sheet.allocated_ascendancy,
            sheet.clear_skill_name,
            sheet.metrics.combined_dps,
            sheet.metrics.speed,
            sheet.metrics.reload_time,
            sheet.metrics.hit_chance,
            sheet.boss_skill_name,
            sheet.boss_dps,
            sheet.metrics.life,
            sheet.metrics.energy_shield,
            sheet.metrics.spirit,
            sheet.metrics.fire_res,
            sheet.metrics.cold_res,
            sheet.metrics.light_res,
            sheet.metrics.worst_max_hit,
            sheet.metrics.worst_max_hit_type,
            sheet.metrics.total_ehp,
            format_pob_weakness_note(&sheet)
        );

        assert!(sheet.allocated_passives >= 35);
        assert_eq!(sheet.metrics.fire_res, 63);
        assert_eq!(sheet.metrics.cold_res, -20);
        assert_eq!(sheet.metrics.light_res, 32);
        assert_eq!(sheet.metrics.worst_max_hit_type, "Cold");
        // M1 verification: Boss skill MUST be Shockburst Shards (NOT Galvanic Rounds primer!)
        assert_eq!(
            sheet.boss_skill_name.as_deref(),
            Some("Shockburst Shards"),
            "M1: Boss skill at Lv 39 must be Shockburst Shards!"
        );
        assert!(sheet.metrics.combined_dps > 600.0);

        let idle_ctrl_alt_c = "Item Class: Gloves\r\nRarity: Unique\r\nIdle Hands\r\nSectioned Bracers\r\n--------\r\nEvasion Rating: 116 (augmented)\r\nEnergy Shield: 40 (augmented)\r\n--------\r\nRequires: Level 28, 33 (augmented) Dex\r\n--------\r\nItem Level: 44\r\n--------\r\nGrants Skill: Level 11 Idle Hands\r\n--------\r\n{ Unique Modifier — Evasion }\n+48(30-50) to Evasion Rating\r\n{ Unique Modifier — Energy Shield }\n+40(30-50) to maximum Energy Shield\r\n{ Unique Modifier — Attribute }\n+18(15-25) to Intelligence\r\n{ Unique Modifier }\nYou count as on Full Mana while at 90% of maximum Mana or above\r\n{ Unique Modifier — Mana, Speed }\n12% increased Skill Speed while on Full Mana\r\n";
        let cmp_idle = handle
            .compare_item(
                PobItemCompareRequest {
                    raw_text: idle_ctrl_alt_c.to_string(),
                    slot_name: None,
                    simulate_fair_sockets: false,
                },
                Duration::from_secs(10),
            )
            .expect("Idle Hands Ctrl+Alt+C compare must succeed");
        let idle_best = cmp_idle.best.as_ref().unwrap();
        println!(
            "  Idle Hands Ctrl+Alt+C -> verdict={} ClearDPS={:+.1}% BossDPS={:?}% EHP={:+.1}% Evasion={:+} FireRes={:+}",
            idle_best.verdict, idle_best.clear_dps_pct, idle_best.boss_dps_pct, idle_best.ehp_pct, idle_best.evasion_delta, idle_best.fire_res_delta
        );
        assert_ne!(idle_best.verdict, "DOWNGRADE");
        assert!(
            idle_best.ehp_pct > 2.0,
            "Idle Hands should remain an EHP upgrade even with honest full_mana=false"
        );
        // With v6.0 full_mana=false default, Full Mana speed only kicks in when Full Mana is enabled:
        let mut fm_cfg = sheet.config.clone();
        fm_cfg.full_mana = true;
        handle
            .update_config(fm_cfg, Duration::from_secs(10))
            .expect("enable full_mana for Idle Hands Full Mana check");
        let cmp_idle_fm = handle
            .compare_item(
                PobItemCompareRequest {
                    raw_text: idle_ctrl_alt_c.to_string(),
                    slot_name: None,
                    simulate_fair_sockets: false,
                },
                Duration::from_secs(10),
            )
            .expect("Idle Hands Full Mana compare must succeed");
        assert!(
            cmp_idle_fm.best.as_ref().unwrap().clear_dps_pct > 5.0,
            "Idle Hands must grant >5% Clear DPS when Full Mana is active"
        );

        // 3. GOLDEN #2: Endgame Lv 85 Gemling Legionnaire + ZERO ilvl bias proof!
        let mut eg_live = LiveState::default();
        eg_live.character.name = "CnvertEndgame".into();
        eg_live.character.class = "Gemling Legionnaire".into();
        eg_live.character.level = 85;
        eg_live.character.total_passive_points = 108;
        eg_live.character.allocated_count = Some(100);
        eg_live.character.asc_allocated_count = 8;
        eg_live.location.area_code = "Map_Endgame_T15".into();
        eg_live.location.area_level = Some(80);
        eg_live.achievements_seen = vec!["FRAct6Complete".into()];
        eg_live.checked_bonuses = vec![
            "a1_beira".into(),
            "a1_freythorn".into(),
            "a1_candle".into(),
            "a2_spires".into(),
            "a3_blackjaw".into(),
            "a3_ignagduk".into(),
            "a4_kin".into(),
            "a5_vial".into(),
            "a5_skull".into(),
        ];
        eg_live.equipped_gear.insert(
            "Weapon".into(),
            json!({ "raw": "Item Class: Crossbows\nRarity: Rare\nStorm Sovereign\nBombard Crossbow\n--------\nItem Level: 82\n--------\n40% increased Physical Damage (rune)\n--------\n145% increased Physical Damage\nAdds 32 to 68 Physical Damage\nAdds 12 to 110 Lightning Damage\n22% increased Attack Speed\n+4 to Level of all Projectile Skills" }),
        );
        eg_live.equipped_gear.insert(
            "BodyArmour".into(),
            json!({ "raw": "Item Class: Body Armours\nRarity: Rare\nAegis Coat\nWaxed Jacket\n--------\nItem Level: 82\n--------\n+120 to maximum Life\n120% increased Evasion and Energy Shield\n+40% to Fire Resistance\n+40% to Cold Resistance\n+40% to Lightning Resistance\n+45 to Spirit" }),
        );
        eg_live.equipped_gear.insert(
            "Helmet".into(),
            json!({ "raw": "Item Class: Helmets\nRarity: Rare\nCrown of Alacrity\nHooded Mask\n--------\nItem Level: 75\n--------\n+85 to maximum Life\n+35% to Fire Resistance\n+35% to Cold Resistance\n+35% to Lightning Resistance" }),
        );
        eg_live.equipped_gear.insert(
            "Ring1".into(),
            json!({ "raw": "Item Class: Rings\nRarity: Rare\nVoltaic Band\nSapphire Ring\n--------\nItem Level: 78\n--------\n+28% to Cold Resistance\n--------\nAdds 12 to 24 Physical Damage to Attacks\n+75 to maximum Life\n+38% to Fire Resistance\n+38% to Lightning Resistance\n+20 to Intelligence" }),
        );
        eg_live.equipped_gear.insert(
            "Ring2".into(),
            json!({ "raw": "Item Class: Rings\nRarity: Rare\nTempest Coil\nRuby Ring\n--------\nItem Level: 78\n--------\n+28% to Fire Resistance\n--------\nAdds 10 to 42 Lightning Damage to Attacks\n+75 to maximum Life\n+38% to Cold Resistance\n+24% to Chaos Resistance" }),
        );

        assert_eq!(compute_act_resistance_penalty(&eg_live), -60);
        let eg_input = build_character_input_from_live(&eg_live, Some(&build), None);
        let eg_sheet = handle
            .sync_character(eg_input, true, Duration::from_secs(15))
            .expect("Endgame Lv 85 sync must succeed");
        println!(
            "GOLDEN #2 Endgame Lv 85 (passives={}): Clear {} = {:.1} DPS | Boss {:?} = {:?} DPS | Life={} | Res F/C/L/Ch={}/{}/{}/{} | EHP={:.1}",
            eg_sheet.allocated_passives,
            eg_sheet.clear_skill_name,
            eg_sheet.metrics.combined_dps,
            eg_sheet.boss_skill_name,
            eg_sheet.boss_dps,
            eg_sheet.metrics.life,
            eg_sheet.metrics.fire_res,
            eg_sheet.metrics.cold_res,
            eg_sheet.metrics.light_res,
            eg_sheet.metrics.chaos_res,
            eg_sheet.metrics.total_ehp,
        );
        assert_eq!(eg_sheet.metrics.fire_res, 75);
        assert_eq!(eg_sheet.metrics.cold_res, 75);
        assert_eq!(eg_sheet.metrics.light_res, 75);
        assert_eq!(eg_sheet.boss_skill_name.as_deref(), Some("Shockburst Shards"));
        assert!(
            eg_sheet.boss_dps.unwrap_or(0.0) > 1000.0,
            "C1: Endgame Set II Boss skill must be armed (got {:?})",
            eg_sheet.boss_dps
        );
        assert!(
            eg_sheet.allocated_passives <= 100,
            "C2: Endgame Lv 85 with allocated_count=100 must NOT get illegal free WS2 passives (got {})",
            eg_sheet.allocated_passives
        );
        assert!(eg_sheet.metrics.combined_dps > 5000.0);

        let identical_ilvl84_helm = "Item Class: Helmets\nRarity: Rare\nCrown of Alacrity\nHooded Mask\n--------\nItem Level: 84\n--------\n+85 to maximum Life\n+35% to Fire Resistance\n+35% to Cold Resistance\n+35% to Lightning Resistance";
        let cmp_ilvl = handle
            .compare_item(
                PobItemCompareRequest {
                    raw_text: identical_ilvl84_helm.to_string(),
                    slot_name: None,
                    simulate_fair_sockets: false,
                },
                Duration::from_secs(10),
            )
            .expect("ilvl invariance compare must succeed");
        let b_ilvl = cmp_ilvl.best.as_ref().unwrap();
        assert_eq!(b_ilvl.clear_dps_pct, 0.0);
        assert_eq!(b_ilvl.ehp_pct, 0.0);
        assert_eq!(b_ilvl.composite_score, 0.0);

        // Remediation #2: Fresh post-swap env in evaluate_item_in_slot must compute TRUE post-swap manaCost
        // (not stale mainEnv!). In PoE 2 1.0.1 Galvanic Rounds mana cost was cut ~62% so dropping +4 Proj
        // Levels at Lv 19->23 rounds to 7 -> 7; verify DPS drops and manaCost never rises on -4 Proj Levels,
        // AND verify a +10 Proj Levels candidate raises post-swap manaCost cleanly from the fresh swapEnv.
        let xbow_no_proj_levels = "Item Class: Crossbows\nRarity: Rare\nStorm Sovereign\nBombard Crossbow\n--------\nItem Level: 82\n--------\n40% increased Physical Damage (rune)\n--------\n145% increased Physical Damage\nAdds 32 to 68 Physical Damage\nAdds 12 to 110 Lightning Damage\n22% increased Attack Speed";
        let cmp_no_proj = handle
            .compare_item(
                PobItemCompareRequest {
                    raw_text: xbow_no_proj_levels.to_string(),
                    slot_name: Some("Weapon 1".to_string()),
                    simulate_fair_sockets: false,
                },
                Duration::from_secs(10),
            )
            .expect("xbow without +Proj levels compare must succeed");
        let best_no_proj = cmp_no_proj.best.as_ref().unwrap();
        let after_no_proj = &best_no_proj.after_metrics;
        assert!(
            eg_sheet.metrics.mana_cost > 0.0,
            "Baseline endgame Galvanic Rounds manaCost must be reconstructed > 0 (got {})",
            eg_sheet.metrics.mana_cost
        );
        assert!(
            after_no_proj.mana_cost <= eg_sheet.metrics.mana_cost,
            "Remediation #2: Dropping +4 Proj Levels must not increase post-swap manaCost (before={}, after={})",
            eg_sheet.metrics.mana_cost,
            after_no_proj.mana_cost
        );
        assert!(
            best_no_proj.clear_dps_pct < -5.0,
            "Dropping +4 Proj Levels must noticeably reduce Clear DPS (got {:+.2}%)",
            best_no_proj.clear_dps_pct
        );

        let xbow_high_proj_levels = "Item Class: Crossbows\nRarity: Rare\nStorm Sovereign\nBombard Crossbow\n--------\nItem Level: 82\n--------\n40% increased Physical Damage (rune)\n--------\n145% increased Physical Damage\nAdds 32 to 68 Physical Damage\nAdds 12 to 110 Lightning Damage\n22% increased Attack Speed\n+10 to Level of all Projectile Skills";
        let cmp_high_proj = handle
            .compare_item(
                PobItemCompareRequest {
                    raw_text: xbow_high_proj_levels.to_string(),
                    slot_name: Some("Weapon 1".to_string()),
                    simulate_fair_sockets: false,
                },
                Duration::from_secs(10),
            )
            .expect("xbow with +10 Proj levels compare must succeed");
        let after_high_proj = &cmp_high_proj.best.as_ref().unwrap().after_metrics;
        assert!(
            after_high_proj.mana_cost > eg_sheet.metrics.mana_cost,
            "Remediation #2: Fresh swapEnv must raise post-swap manaCost on +10 Proj Levels (before={}, after={})",
            eg_sheet.metrics.mana_cost,
            after_high_proj.mana_cost
        );

        // Remediation #5a: import_character_json MUST reject GGG error / malformed payloads BEFORE arc_new_build()
        // without wiping the active warm build state!
        for bad_payload in [
            r#"{"error":{"code":6}}"#,
            r#"{"error":{"code":6,"message":"Forbidden"}}"#,
            r#"{}"#,
            r#"{"character":"invalid"}"#,
        ] {
            let rej = handle
                .import_character_json(bad_payload.to_string())
                .expect("rejected import_character_json should return JSON response");
            assert_eq!(
                rej["ok"],
                Value::Bool(false),
                "import_character_json must reject payload {bad_payload}: {rej}"
            );
            assert!(
                rej["error"].as_str().map(|s| !s.is_empty()).unwrap_or(false),
                "rejected payload {bad_payload} must include error message: {rej}"
            );
        }
        let preserved_sheet = handle
            .get_character_sheet(Duration::from_secs(10))
            .expect("warm character sheet must remain intact after rejected import_character_json");
        assert_eq!(
            preserved_sheet.level, 85,
            "Remediation #5a: Rejected import_character_json must NOT wipe active build level"
        );
        assert_eq!(preserved_sheet.metrics.fire_res, 75);
        assert!(
            preserved_sheet.metrics.combined_dps > 5000.0,
            "Remediation #5a: Rejected import_character_json must NOT wipe active build DPS"
        );

        // Remediation #5b: import_character_json sanitizes empty-value properties on items/skills/supports
        // and sets default enemyDistance = 40 (4.0m Clear baseline)
        let sanitized_char_json = json!({
            "character": {
                "name": "SanitizedMerc",
                "class": "Mercenary",
                "league": "Standard",
                "level": 40,
                "equipment": [
                    {
                        "inventoryId": "Ring",
                        "frameType": 2,
                        "name": "Clean Band",
                        "typeLine": "Ruby Ring",
                        "ilvl": 40,
                        "properties": [
                            { "name": "Quality", "values": [] },
                            { "name": "Armour", "values": [["not_a_number", 0]] }
                        ],
                        "explicitMods": ["+30 to maximum Life"]
                    }
                ],
                "skills": [
                    {
                        "typeLine": "Rapid Shot",
                        "properties": [
                            { "name": "Attack, Projectile, Crossbow", "values": [] },
                            { "name": "Level", "values": [["10", 0]] },
                            { "name": "TagWithoutValues", "values": [] },
                            { "name": "AnotherEmptyProp", "values": [] }
                        ],
                        "socketedItems": [
                            {
                                "typeLine": "Rapid Attacks I",
                                "support": true,
                                "properties": [
                                    { "name": "Support", "values": [] },
                                    { "name": "Level", "values": [] }
                                ]
                            }
                        ]
                    }
                ],
                "passives": { "hashes": [] }
            }
        })
        .to_string();
        let imp_ok = handle
            .import_character_json(sanitized_char_json)
            .expect("sanitized import_character_json must succeed");
        assert_eq!(
            imp_ok["ok"],
            Value::Bool(true),
            "Remediation #5b: empty-value properties must be sanitized cleanly, got: {imp_ok}"
        );
        assert_eq!(
            imp_ok["sheet"]["config"]["enemyDistance"].as_u64(),
            Some(40),
            "Remediation #5b: imported character must default enemyDistance to 40 (4.0m)"
        );

        handle.shutdown();
    }

    #[test]
    fn v60_defaults_spirit_budgeting_and_weakness_warnings() {
        // (d) Verify full_mana: false & enemy_distance: 40 defaults everywhere
        let def_cfg = PobCombatConfig::default();
        assert!(!def_cfg.full_mana, "PobCombatConfig::default().full_mana must be false");
        assert_eq!(def_cfg.enemy_distance, 40, "PobCombatConfig::default().enemy_distance must be 40 (4.0m)");

        let build = load_embedded_build_parsed();
        let live39 = cnvert_lv39_live_state();
        let inp39 = build_character_input_from_live(&live39, Some(&build), None);
        assert!(!inp39.config.full_mana, "build_character_input_from_live default full_mana must be false");
        assert_eq!(inp39.config.enemy_distance, 40, "build_character_input_from_live default enemy_distance must be 40");

        // (b) Verify support Spirit flat & multiplier costs
        assert_eq!(support_spirit_cost_for_id("Metadata/Items/Gems/SupportGemClarity"), (10, 1.0));
        assert_eq!(support_spirit_cost_for_id("Metadata/Items/Gems/SupportGemClarityTwo"), (20, 1.0));
        assert_eq!(support_spirit_cost_for_id("Metadata/Items/Gems/SupportGemCannibalism"), (15, 1.0));
        assert_eq!(support_spirit_cost_for_id("Metadata/Items/Gems/SupportGemCannibalismTwo"), (30, 1.0));
        assert_eq!(support_spirit_cost_for_id("Metadata/Items/Gems/SupportGemVitality"), (20, 1.0));
        assert_eq!(support_spirit_cost_for_id("Metadata/Items/Gems/SupportGemVitalityTwo"), (40, 1.0));
        assert_eq!(support_spirit_cost_for_id("Metadata/Items/Gems/SupportGemPrecision"), (10, 1.0));
        assert_eq!(support_spirit_cost_for_id("Metadata/Items/Gems/SupportGemPrecisionTwo"), (20, 1.0));
        // PoE 2 1.0 manaMultiplier-only supports cost 0 Spirit
        assert_eq!(support_spirit_cost_for_id("Metadata/Items/Gems/SupportGemBlind"), (0, 1.0));
        assert_eq!(support_spirit_cost_for_id("Surprise Attack"), (0, 1.0));
        assert_eq!(support_spirit_cost_for_id("Metadata/Items/Gems/SupportGemProfusion"), (0, 1.0));
        assert_eq!(support_spirit_cost_for_id("Metadata/Items/Gems/SupportGemProfusionTwo"), (0, 1.0));
        assert_eq!(support_spirit_cost_for_id("Charge Profusion"), (0, 1.0));
        assert_eq!(support_spirit_cost_for_id("Energy Retention"), (0, 1.0));
        // Real PoE 2 1.0 Spirit reservation multiplier supports
        assert_eq!(support_spirit_cost_for_id("Hulking Minions"), (0, 1.30));
        assert_eq!(support_spirit_cost_for_id("Heightened Curse"), (0, 1.40));

        // Cnvert Lv 39 has 30 Spirit -> Herald of Thunder (30) stays ON, but Clarity I (+10) & Cannibalism I (+15) MUST be disabled!
        let hot = inp39
            .skills
            .iter()
            .find(|g| g.gems.iter().any(|gm| gm.game_id.as_deref().unwrap_or("").contains("HeraldOfThunder")))
            .expect("Herald of Thunder group present at Lv 39");
        assert!(hot.enabled, "Herald of Thunder (30 Spirit) must stay enabled with 30 Spirit");
        let clarity_on = hot.gems.iter().any(|gm| gm.game_id.as_deref().unwrap_or("").contains("Clarity") && gm.enabled);
        let cannib_on = hot.gems.iter().any(|gm| gm.game_id.as_deref().unwrap_or("").contains("Cannibalism") && gm.enabled);
        assert!(!clarity_on, "Clarity I (+10 Spirit) must be disabled at 30 Spirit to avoid overcap");
        assert!(!cannib_on, "Cannibalism I (+15 Spirit) must be disabled at 30 Spirit to avoid overcap");

        // Lv 69 with 100 Campaign Spirit -> Herald (30) + Wind Dancer (30) + Clarity II (+20) + Cannibalism I (+15) = 95/100 Spirit,
        // while Combat Frenzy + Charge Regulation stay OFF until 120+ Spirit!
        let mut live100 = LiveState::default();
        live100.character.class = "Gemling Legionnaire".into();
        live100.character.level = 69;
        live100.checked_bonuses = vec!["a1_freythorn".into(), "a3_ignagduk".into(), "a5_skull".into()];
        let inp100 = build_character_input_from_live(&live100, Some(&build), None);
        let find_group100 = |needle: &str| {
            inp100
                .skills
                .iter()
                .find(|g| g.gems[0].game_id.as_deref().unwrap_or("").to_ascii_lowercase().contains(needle))
                .unwrap_or_else(|| panic!("missing group {needle} at Lv 69"))
        };
        let hot100 = find_group100("heraldofthunder");
        assert!(hot100.enabled, "Herald of Thunder must stay ON at 100 Spirit");
        assert!(
            hot100.gems.iter().any(|gm| gm.game_id.as_deref().unwrap_or("").contains("ClarityTwo") && gm.enabled),
            "Clarity II (+20 Sp) must stay visible & ON at Lv 69 with 100 Spirit (95/100 total)"
        );
        assert!(
            hot100.gems.iter().any(|gm| gm.game_id.as_deref().unwrap_or("").contains("Cannibalism") && gm.enabled),
            "Cannibalism I (+15 Sp) must stay visible & ON at Lv 69 with 100 Spirit (95/100 total)"
        );
        assert!(find_group100("winddancer").enabled, "Wind Dancer must stay ON at 100 Spirit");
        assert!(!find_group100("combatfrenzy").enabled, "Combat Frenzy must stay OFF at 100 Spirit without Charge Regulation");
        assert!(!find_group100("chargeinfusion").enabled, "Charge Regulation must stay OFF at 100 Spirit");

        // Lv 85 with exact 120 Spirit -> all 4x 30-Spirit buffs stay ON (120/120), while Clarity II (+20) & Cannibalism I (+15) are disabled!
        let mut live120 = LiveState::default();
        live120.character.class = "Gemling Legionnaire".into();
        live120.character.level = 85;
        live120.checked_bonuses = vec!["a1_freythorn".into(), "a3_ignagduk".into(), "a5_skull".into()];
        live120.equipped_gear.insert(
            "BodyArmour".into(),
            json!({ "raw": "Item Class: Body Armours\nRarity: Rare\nExact Spirit Coat\nWaxed Jacket\n--------\nItem Level: 80\n--------\n+20 to Spirit" }),
        );
        let inp120 = build_character_input_from_live(&live120, Some(&build), None);
        let find_group = |needle: &str| {
            inp120
                .skills
                .iter()
                .find(|g| g.gems[0].game_id.as_deref().unwrap_or("").to_ascii_lowercase().contains(needle))
                .unwrap_or_else(|| panic!("missing group {needle}"))
        };
        let hot120 = find_group("heraldofthunder");
        assert!(hot120.enabled, "Herald of Thunder must stay ON at 120 Spirit");
        assert!(
            hot120.gems.iter().any(|gm| gm.game_id.as_deref().unwrap_or("").contains("ClarityTwo") && !gm.enabled),
            "Clarity II (+20 Sp) must be disabled at exact 120/120 Spirit Overdrive"
        );
        assert!(
            hot120.gems.iter().any(|gm| gm.game_id.as_deref().unwrap_or("").contains("Cannibalism") && !gm.enabled),
            "Cannibalism I (+15 Sp) must be disabled at exact 120/120 Spirit Overdrive"
        );
        assert!(find_group("winddancer").enabled, "Wind Dancer must stay ON at 120 Spirit");
        assert!(find_group("combatfrenzy").enabled, "Combat Frenzy must stay ON at 120 Spirit");
        assert!(find_group("chargeinfusion").enabled, "Charge Regulation must stay ON at 120 Spirit");

        // Also verify Pass 2 real multiplier-support budgeting (Hulking Minions 1.30x, Heightened Curse 1.40x)
        // AND confirm manaMultiplier-only Charge Profusion II / Energy Retention stay enabled (0 Spirit) at exact 120 Spirit
        let mult_build = json!({
            "skills": [
                { "id": "Metadata/Items/Gems/SkillGemHeraldOfThunder", "minLevel": 1, "maxLevel": 100, "supports": [
                    { "id": "Metadata/Items/Gems/SupportGemProfusionTwo", "minLevel": 1, "maxLevel": 100 }
                ]},
                { "id": "Metadata/Items/Gem/SkillGemWindDancer", "minLevel": 1, "maxLevel": 100, "supports": [
                    { "id": "Hulking Minions", "minLevel": 1, "maxLevel": 100 }
                ]},
                { "id": "Metadata/Items/Gem/SkillGemCombatFrenzy", "minLevel": 1, "maxLevel": 100, "supports": [
                    { "id": "Heightened Curse", "minLevel": 1, "maxLevel": 100 },
                    { "id": "Energy Retention", "minLevel": 1, "maxLevel": 100 }
                ]},
                { "id": "Metadata/Items/Gem/SkillGemChargeInfusion", "minLevel": 1, "maxLevel": 100, "supports": [] }
            ]
        });
        let inp_mult = build_character_input_from_live(&live120, Some(&mult_build), None);
        let hot_m = inp_mult.skills.iter().find(|g| g.gems[0].game_id.as_deref().unwrap_or("").contains("HeraldOfThunder")).unwrap();
        let wd_m = inp_mult.skills.iter().find(|g| g.gems[0].game_id.as_deref().unwrap_or("").contains("WindDancer")).unwrap();
        let cf_m = inp_mult.skills.iter().find(|g| g.gems[0].game_id.as_deref().unwrap_or("").contains("CombatFrenzy")).unwrap();
        assert!(hot_m.enabled && hot_m.gems.iter().any(|gm| gm.game_id.as_deref().unwrap_or("").contains("ProfusionTwo") && gm.enabled),
            "Charge Profusion II costs 0 Spirit and must stay enabled at exact 120 Spirit");
        assert!(wd_m.enabled && wd_m.gems.iter().any(|gm| gm.game_id.as_deref().unwrap_or("").contains("Hulking Minions") && !gm.enabled),
            "Hulking Minions (1.30x = +9 Spirit) must be disabled at exact 120 Spirit");
        assert!(cf_m.enabled && cf_m.gems.iter().any(|gm| gm.game_id.as_deref().unwrap_or("").contains("Heightened Curse") && !gm.enabled),
            "Heightened Curse (1.40x = +12 Spirit) must be disabled at exact 120 Spirit");
        assert!(cf_m.gems.iter().any(|gm| gm.game_id.as_deref().unwrap_or("").contains("Energy Retention") && gm.enabled),
            "Energy Retention costs 0 Spirit and must stay enabled at exact 120 Spirit");

        // Verify weakness banner flags BOTH strict Spirit overcap AND Boss Mana starvation
        let fake_sheet = PobCharacterSheet {
            class_name: "Mercenary".into(),
            ascendancy_name: "Gemling Legionnaire".into(),
            level: 85,
            tree_version: "1_0".into(),
            allocated_passives: 100,
            allocated_ascendancy: 8,
            clear_skill_name: "Rapid Shot".into(),
            boss_skill_name: Some("Shockburst Shards".into()),
            boss_dps: Some(25000.0),
            boss_dps_single_frag: None,
            boss_pulse_dps: None,
            boss_proj_count: None,
            boss_dps_merged: None,
            metrics: PobOutputMetrics {
                fire_res: 75,
                cold_res: 75,
                light_res: 75,
                hit_chance: 100.0,
                worst_max_hit: 5000,
                worst_max_hit_type: "Physical".into(),
                total_ehp: 15000.0,
                spirit: 120,
                spirit_unreserved: 0,
                spirit_reserved_strict: 129,
                spirit_unreserved_strict: -9,
                spirit_headroom_warning: Some("Spirit overcap: 129/120 (-9 unreserved)".into()),
                mana_cost: 13.0,
                mana_cost_per_sec: 165.0,
                boss_mana_recovery: 42.0,
                mana_sustain_net: -123.0,
                ..Default::default()
            },
            equipped_slots: BTreeMap::new(),
            active_slots: Vec::new(),
            weapon_2_locked: true,
            skills: Vec::new(),
            config: PobCombatConfig::default(),
            sync_ms: 0,
        };
        let note = format_pob_weakness_note(&fake_sheet);
        assert!(note.contains("Spirit overcap"), "Weakness note must surface strict Spirit overcap, got: {note}");
        assert!(note.contains("Boss Mana Starvation"), "Weakness note must flag Boss Mana starvation, got: {note}");
        assert!(note.contains("Efficiency"), "Mana starvation warning must suggest Efficiency I/II, got: {note}");
    }

    #[test]
    fn v60_remediation_multiclass_spirit_buffs_and_supports() {
        // Meta triggers (verified against PoE 2 1.0 Data/Skills/*.lua)
        assert_eq!(spirit_cost_for_skill_id("MetaCastOnCritPlayer"), Some(100));
        assert_eq!(spirit_cost_for_skill_id("Metadata/Items/Gems/SkillGemCastOnCriticalStrike"), Some(100));
        assert_eq!(spirit_cost_for_skill_id("MetaCastOnDodgePlayer"), Some(100));
        assert_eq!(spirit_cost_for_skill_id("MetaCastOnElementalAilmentPlayer"), Some(100));
        assert_eq!(spirit_cost_for_skill_id("MetaCastOnMinionDeathPlayer"), Some(30));
        assert_eq!(spirit_cost_for_skill_id("Cast on Minion Death"), Some(30));

        // 100-Spirit multi-class buffs
        for s in ["Archmage", "Trinity", "Rhoa Mount", "Eternal Rage", "ArchmagePlayer", "RhoaMountPlayer"] {
            assert_eq!(spirit_cost_for_skill_id(s), Some(100), "expected 100 Spirit for {s}");
        }

        // 60-Spirit multi-class buffs (plus safe Sacrifice exclusion for non-Spirit Sacrifice variants)
        for s in [
            "Elemental Conflux",
            "Sacrifice",
            "SacrificePlayer",
            "Metadata/Items/Gems/SkillGemSacrifice",
            "Elemental Invocation",
            "Feral Invocation",
            "Wolf Pack",
            "Projected Mirage",
            "Metadata/Items/Gems/SkillGemMirageArcher",
            "MetaMirageArcherPlayer",
        ] {
            assert_eq!(spirit_cost_for_skill_id(s), Some(60), "expected 60 Spirit for {s}");
        }
        assert_eq!(spirit_cost_for_skill_id("Ritual Sacrifice"), None);
        assert_eq!(spirit_cost_for_skill_id("Blood Sacrifice"), None);
        assert_eq!(spirit_cost_for_skill_id("Self Sacrifice"), None);

        // 30-Spirit multi-class buffs
        for s in [
            "Arctic Armour",
            "Withering Presence",
            "Mana Remnants",
            "Raging Spirits",
            "Siphon Elements",
            "Convalescence",
            "Plague Bearer",
            "Barkskin",
            "Iron Ward",
            "Magma Barrier",
            "Shard Scavenger",
            "Defiance Banner",
            "Dread Banner",
            "War Banner",
        ] {
            assert_eq!(spirit_cost_for_skill_id(s), Some(30), "expected 30 Spirit for {s}");
        }

        // Normalized spaces/underscores/apostrophes + multi-class multiplier supports
        assert_eq!(support_spirit_cost_for_id("Puppet Master I"), (15, 1.0));
        assert_eq!(support_spirit_cost_for_id("Puppet Master II"), (30, 1.0));
        assert_eq!(support_spirit_cost_for_id("Puppet_Master_II"), (30, 1.0));
        assert_eq!(support_spirit_cost_for_id("Metadata/Items/Gems/SkillGemPuppetMasterTwoSupport"), (30, 1.0));
        assert_eq!(support_spirit_cost_for_id("Strong Hearted"), (15, 1.0));
        assert_eq!(support_spirit_cost_for_id("Cool Headed"), (15, 1.0));
        assert_eq!(support_spirit_cost_for_id("Cool_Headed"), (15, 1.0));

        assert_eq!(support_spirit_cost_for_id("Hulking Minions"), (0, 1.30));
        assert_eq!(support_spirit_cost_for_id("Heightened Curse"), (0, 1.40));
        assert_eq!(support_spirit_cost_for_id("Metadata/Items/Gems/SkillGemCurseEffectSupport"), (0, 1.40));
        assert_eq!(support_spirit_cost_for_id("Durability"), (0, 1.10));
        assert_eq!(support_spirit_cost_for_id("Durability II"), (0, 1.10));
        assert_eq!(support_spirit_cost_for_id("Essence Harvest"), (0, 1.10));
        assert_eq!(support_spirit_cost_for_id("Energy Retention"), (0, 1.0));
        assert_eq!(support_spirit_cost_for_id("Find Weakness"), (0, 1.20));
        assert_eq!(support_spirit_cost_for_id("Metadata/Items/Gems/SkillGemAmbushSupport"), (0, 1.20));
        assert_eq!(support_spirit_cost_for_id("Khatal's Rejuvenation"), (0, 1.20));
        assert_eq!(support_spirit_cost_for_id("Dialla's Desire"), (0, 0.90));

        // v7.2.0: Spectre (50), Enduring Legacy (60), and level-scaled Skeletal Minion Spirit costs
        assert_eq!(spirit_cost_for_skill_id("Spectre: {0}"), Some(50));
        assert_eq!(spirit_cost_for_skill_id("SummonSpectrePlayer"), Some(50));
        assert_eq!(spirit_cost_for_skill_id("Enduring Legacy"), Some(60));
        assert_eq!(spirit_cost_for_skill_id("EnduringLegacyReservationPlayer"), Some(60));
        assert_eq!(spirit_cost_for_skill_id_at_level("Skeletal Brute", 1), Some(165));
        assert_eq!(spirit_cost_for_skill_id_at_level("Skeletal Brute", 20), Some(48));
        assert_eq!(spirit_cost_for_skill_id_at_level("Skeletal Frost Mage", 10), Some(43));
        assert_eq!(spirit_cost_for_skill_id_at_level("Skeletal Storm Mage", 10), Some(42));
        assert_eq!(spirit_cost_for_skill_id_at_level("Skeletal Sniper", 20), Some(30));
        assert_eq!(spirit_cost_for_skill_id_at_level("Skeletal Warrior", 20), Some(20));

        // Empty class must NEVER leak stale equipped_xbow
        let mut blank_live = LiveState::default();
        blank_live.equipped_xbow = Some(json!({ "raw": "Item Class: Crossbows\nRarity: Rare\nGhost\nDyad Crossbow\n" }));
        let blank_inp = build_character_input_from_live(&blank_live, None, None);
        assert!(!blank_inp.equipped_gear.contains_key("Weapon 1"));
    }

    #[test]
    fn phase0_non_merc_freeform_never_injects_merc_passives_or_rapid_shot() {
        // 1. Freeform Monk (Invoker) with manual tree allocations and NO scanned skills yet
        let mut monk = LiveState::default();
        monk.character.name = "ZenStriker".into();
        monk.character.class = "Invoker".into();
        monk.character.level = 45;
        monk.character.asc_allocated_count = 4;
        monk.character.allocated_node_ids = vec!["12345".into(), "23456".into()];
        monk.equipped_xbow = Some(json!({
            "raw": "Item Class: Crossbows\nRarity: Rare\nStale Crossbow\nDyad Crossbow\n"
        }));
        monk.equipped_gear.insert(
            "Weapon".into(),
            json!({ "raw": "Item Class: Quarterstaves\nRarity: Rare\nTempest Staff\nGothic Quarterstaff\n--------\nItem Level: 45\n" }),
        );

        let monk_input = build_character_input_from_live(&monk, None, None);
        assert_eq!(monk_input.class_name, "Invoker");
        assert!(
            monk_input.ascendancy_name.is_empty(),
            "Non-Mercenary must NEVER inherit Gemling ascendancy from .build"
        );
        assert_eq!(monk_input.passive_node_ids, vec![12345, 23456]);
        assert!(
            monk_input.passive_string_ids.is_empty(),
            "Non-Mercenary must NEVER receive Mercenary .build passive string IDs"
        );
        assert!(
            monk_input.skills.is_empty(),
            "Freeform non-Mercenary without scanned skills must NOT be injected with Rapid Shot, got {:?}",
            monk_input.skills
        );

        // 2. Non-Mercenary Witch with real custom_skills + empty Weapon 1 must NOT pull stale equipped_xbow
        let mut witch = LiveState::default();
        witch.character.class = "Blood Mage".into();
        witch.character.level = 72;
        witch.equipped_xbow = Some(json!({
            "raw": "Item Class: Crossbows\nRarity: Rare\nStale Crossbow\nDyad Crossbow\n"
        }));
        witch.custom_skills = Some(vec![PobSkillGroupInput {
            label: "Spark".into(),
            role: "clear".into(),
            enabled: true,
            include_in_full_dps: true,
            weapon_set: 0,
            gems: vec![PobGemInput {
                name: "Spark".into(),
                game_id: None,
                level: 16,
                quality: 20,
                enabled: true,
                count: 1,
                skill_minion: None,
                skill_minion_skill: None,
            }],
        }]);
        let witch_input = build_character_input_from_live(&witch, None, None);
        assert_eq!(witch_input.class_name, "Blood Mage");
        assert!(!witch_input.equipped_gear.contains_key("Weapon 1"));
        assert_eq!(witch_input.skills.len(), 1);
        assert_eq!(witch_input.skills[0].gems[0].name, "Spark");

        // 3. ARC Gemling with active_build = Some(&build) keeps 100% intact .build passives & skills
        let build = load_embedded_build_parsed();
        let merc = cnvert_lv39_live_state();
        let merc_input = build_character_input_from_live(&merc, Some(&build), None);
        assert!(merc_input.passive_string_ids.len() >= 40);
        assert!(!merc_input.skills.is_empty());
    }

    #[test]
    fn v730_preserves_custom_mods_config_inputs_minion_gems_and_tree_jewel_slots() {
        assert_eq!(normalize_gear_slot_key("Jewel 26725"), "Jewel 26725");
        assert_eq!(normalize_gear_slot_key("jewel 26725"), "Jewel 26725");
        assert_eq!(normalize_gear_slot_key("Jewel26725"), "Jewel 26725");
        assert_eq!(normalize_gear_slot_key("Jewel1"), "Jewel1");

        let mut live = LiveState::default();
        live.character.class = "Infernalist".into();
        live.character.level = 88;
        live.equipped_gear.insert(
            "jewel 26725".into(),
            json!({ "raw": "Rarity: Rare\nGhoul Eye\nRuby\n--------\n+12% to Fire Resistance" }),
        );
        live.pob_import = Some(json!({
            "className": "Witch",
            "ascendClassName": "Infernalist",
            "level": 88,
            "nodes": ["100", "200", "26725"],
            "customMods": "Enemies are Intimidated\n+15% to Fire Resistance\nEnemies are Intimidated",
            "importedConfigInputs": {
                "conditionEnemyShocked": true,
                "conditionShockEffect": 30,
                "usePowerCharges": true,
                "overridePowerCharges": 3,
                "enemyIsBoss": "Pinnacle",
                "enemyDistance": 15,
                "resistancePenalty": -50,
                "multiplierRage": 25,
                "conditionEnemyLightningExposure": true,
                "multiplierWitheredStackCountSelf": 10
            },
            "skills": [
                {
                    "index": 1,
                    "label": "Spectres",
                    "enabled": true,
                    "isMain": true,
                    "includeInFullDPS": true,
                    "weaponSet": 0,
                    "gems": [
                        {
                            "name": "Spectre: Vaal Guard",
                            "level": 20,
                            "quality": 20,
                            "enabled": true,
                            "count": 7,
                            "skillMinion": "VaalGuard",
                            "skillMinionSkill": 2
                        }
                    ]
                }
            ]
        }));

        let inp = build_character_input_from_live(&live, None, None);
        assert!(inp.equipped_gear.contains_key("Jewel 26725"));
        assert_eq!(
            inp.config.custom_mods,
            vec!["Enemies are Intimidated", "+15% to Fire Resistance"]
        );
        assert_eq!(
            inp.config.imported_config_inputs.get("conditionEnemyShocked"),
            Some(&json!(true))
        );
        assert_eq!(
            inp.config.imported_config_inputs.get("multiplierWitheredStackCountSelf"),
            Some(&json!(10))
        );
        // Critical #2: overlapping PobCombatConfig fields MUST be seeded from importedConfigInputs when user_config == None!
        assert!(inp.config.enemy_shocked, "conditionEnemyShocked must seed enemy_shocked=true");
        assert_eq!(inp.config.shock_effect, Some(30));
        assert!(inp.config.use_power_charges, "usePowerCharges must seed use_power_charges=true");
        assert_eq!(inp.config.power_charges, Some(3));
        assert_eq!(inp.config.enemy_is_boss, "Pinnacle");
        assert_eq!(inp.config.enemy_distance, 15);
        assert_eq!(inp.config.resistance_penalty, -50);
        assert!(!inp.config.auto_resistance_penalty, "explicit imported resistancePenalty must disable auto override");
        assert_eq!(inp.config.rage, Some(25));
        assert!(inp.config.enemy_lightning_exposure);
        assert_eq!(inp.skills.len(), 1);
        let gm = &inp.skills[0].gems[0];
        assert_eq!(gm.count, 7);
        assert_eq!(gm.skill_minion.as_deref(), Some("VaalGuard"));
        assert_eq!(gm.skill_minion_skill, Some(2));

        // Repeated sync with user_config containing overlapping custom_mods must NEVER duplicate lines
        let user_cfg = PobCombatConfig {
            custom_mods: vec!["enemies are intimidated".into(), "+20 to Spirit".into()],
            ..Default::default()
        };
        let inp2 = build_character_input_from_live(&live, None, Some(&user_cfg));
        assert_eq!(
            inp2.config.custom_mods,
            vec![
                "Enemies are Intimidated",
                "+15% to Fire Resistance",
                "+20 to Spirit"
            ]
        );
        assert_eq!(
            inp2.config.imported_config_inputs.get("multiplierWitheredStackCountSelf"),
            Some(&json!(10))
        );

        // custom_skills also preserves count / skill_minion / skill_minion_skill verbatim
        live.custom_skills = Some(inp.skills.clone());
        let inp3 = build_character_input_from_live(&live, None, None);
        assert_eq!(inp3.skills[0].gems[0].count, 7);
        assert_eq!(inp3.skills[0].gems[0].skill_minion.as_deref(), Some("VaalGuard"));
        assert_eq!(inp3.skills[0].gems[0].skill_minion_skill, Some(2));
    }

    #[test]
    fn campaign_spirit_and_quest_mods_never_double_count_with_quest_reward_nodes() {
        // Reproduces exact live Cnvert (Lv 69 Gemling) state:
        // - All 3 campaign skulls + 4 life/res nodes exist natively in `pobImport.questRewardNodes` (100 real Spirit)
        // - Stale `"Omen Quests & Custom"` block also left 5 overlapping lines in `pobImport.customMods`
        // - `checkedBonuses` only has `a1_freythorn` (missing `a3_ignagduk` / `a5_skull`)
        let mut live = LiveState::default();
        live.character.class = "Gemling Legionnaire".into();
        live.character.level = 69;
        live.checked_bonuses = vec!["a1_freythorn".into()];
        live.auto_checked_bonuses = vec!["a1_freythorn".into()];
        live.pob_import = Some(json!({
            "className": "Mercenary",
            "ascendClassName": "Gemling Legionnaire",
            "level": 69,
            "nodes": ["100"],
            "questRewardNodes": [7855, 9654, 14354, 17386, 22820, 30762, 34570, 46213, 48343, 49123, 49308, 52660, 55625, 61559, 61963, 64768],
            "customMods": "+10% to Cold Resistance\n+20 to maximum Life\n+30 to Spirit\n+10% to Lightning Resistance\n+10% to Fire Resistance\nEnemies are Intimidated"
        }));

        // 1. estimate_available_spirit must read authoritative questRewardNodes (= 100), NOT 30 and NOT 130!
        assert_eq!(
            estimate_available_spirit(&live, &BTreeMap::new()),
            100,
            "3 campaign skull quest nodes (46213+14354+55625) must evaluate to exact 100 Spirit"
        );

        // 2. build_character_input_from_live must strip all 5 redundant quest stat lines from custom_mods
        //    while keeping genuine non-quest custom mods ("Enemies are Intimidated") intact!
        let inp = build_character_input_from_live(&live, None, None);
        assert_eq!(
            inp.config.custom_mods,
            vec!["Enemies are Intimidated"],
            "All 5 quest customMod lines covered by questRewardNodes must be stripped, keeping non-quest mods"
        );
        assert!(inp.quest_reward_node_ids.contains(&46213));
        assert!(inp.quest_reward_node_ids.contains(&14354));
        assert!(inp.quest_reward_node_ids.contains(&55625));

        // 3. When questRewardNodes is EMPTY, multiset-max merging preserves stacked 2x "+30 to Spirit" + "+40 to Spirit"
        //    (= 100 Spirit) without double-counting when BOTH checked_bonuses and pobImport.customMods list them!
        let mut legacy = LiveState::default();
        legacy.character.class = "Gemling Legionnaire".into();
        legacy.character.level = 69;
        legacy.checked_bonuses = vec!["a1_freythorn".into(), "a3_ignagduk".into(), "a5_skull".into()];
        legacy.pob_import = Some(json!({
            "className": "Mercenary",
            "ascendClassName": "Gemling Legionnaire",
            "level": 69,
            "nodes": ["100"],
            "questRewardNodes": [],
            "customMods": "+30 to Spirit\n+30 to Spirit\n+40 to Spirit\nEnemies are Intimidated"
        }));
        let inp_legacy = build_character_input_from_live(&legacy, None, None);
        let spirit_30_count = inp_legacy
            .config
            .custom_mods
            .iter()
            .filter(|m| m.eq_ignore_ascii_case("+30 to Spirit"))
            .count();
        let spirit_40_count = inp_legacy
            .config
            .custom_mods
            .iter()
            .filter(|m| m.eq_ignore_ascii_case("+40 to Spirit"))
            .count();
        assert_eq!(spirit_30_count, 2, "Act 1 + Act 3 skulls must produce exactly 2x '+30 to Spirit', not 4x");
        assert_eq!(spirit_40_count, 1, "Act 5 skull must produce exactly 1x '+40 to Spirit', not 2x");
        assert!(inp_legacy.config.custom_mods.iter().any(|m| m == "Enemies are Intimidated"));
    }
}
