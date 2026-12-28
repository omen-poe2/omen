//! Pure deterministic PoE 2 Build Diagnosis, Safe Slot Attribute Ceiling,
//! and Post-Simulation Candidate Build-Issue Diff engine (v8.7.0).

use super::ShopperWantedMod;
use crate::pob_engine::types::{PobCharacterSheet, PobOutputMetrics, PobSlotDelta};
use once_cell::sync::Lazy;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SlotAttrCeilings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lvl_max: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub str_max: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dex_max: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub int_max: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct BuildIssue {
    pub id: String,
    /// `"critical"` | `"high"` | `"medium"`
    pub severity: String,
    pub kind: String,
    pub label: String,
    pub detail: String,
    pub deficit_val: f64,
    pub recommended_slots: Vec<String>,
    pub goal_mode: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suggested_min_spirit: Option<f64>,
    #[serde(default)]
    pub suggested_mods: Vec<ShopperWantedMod>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct BuildDiagnosis {
    pub ok: bool,
    pub health_score: f64,
    pub top_goal: String,
    pub issues: Vec<BuildIssue>,
    pub default_attr_ceilings: BTreeMap<String, SlotAttrCeilings>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CandidateFixEvaluation {
    pub issues_fixed: Vec<String>,
    pub issues_broken: Vec<String>,
    /// `"FIXES"` | `"PASS"` | `"BREAKS"`
    pub status: String,
    pub fix_score: f64,
}

static BOOTS_MS_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)(\d+(?:\.\d+)?)%\s+increased\s+movement\s+speed").unwrap());
static FLAT_ALL_ATTR_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)\+?(\d+)\s+to\s+all\s+attributes\b").unwrap());
static FLAT_DUAL_ATTR_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)\+?(\d+)\s+to\s+(strength|dexterity|intelligence)\s+and\s+(strength|dexterity|intelligence)\b").unwrap()
});
static FLAT_SINGLE_ATTR_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)\+?(\d+)\s+to\s+(strength|dexterity|intelligence)\b").unwrap()
});
static ELE_ALL_RES_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)\+?(\d+)%\s+to\s+all\s+elemental\s+resistances?\b").unwrap());
static ELE_FIRE_RES_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)\+?(\d+)%\s+to\s+fire\s+resistance\b").unwrap());
static ELE_COLD_RES_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)\+?(\d+)%\s+to\s+cold\s+resistance\b").unwrap());
static ELE_LIGHT_RES_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)\+?(\d+)%\s+to\s+lightning\s+resistance\b").unwrap());
static CHAOS_RES_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)\+?(\d+)%\s+to\s+chaos\s+resistance\b").unwrap());
static DUAL_RES_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)\+?(\d+)%\s+to\s+(fire|cold|lightning|chaos)\s+and\s+(fire|cold|lightning|chaos)\s+resistances?\b").unwrap()
});
static FLAT_SPIRIT_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)\+?(\d+)\s+to\s+spirit\b").unwrap());

/// Parses how much of a diagnosed stat (`fire_res`, `cold_res`, `light_res`, `chaos_res`,
/// `spirit`, `str`, `dex`, `int`) an equipped item's raw text currently contributes, so
/// Build Diagnosis ranks low-contribution Rare slots first and replacement queries ask for
/// `current_slot_value + deficit` instead of downgrading the stat being replaced!
pub fn parse_slot_stat_contribution(raw_text: &str, stat_key: &str) -> f64 {
    let key = stat_key.trim().to_ascii_lowercase();
    if key == "str" || key == "explicit.stat_4080418644" {
        return parse_flat_attr_bonuses_from_raw(raw_text).0;
    }
    if key == "dex" || key == "explicit.stat_3261801346" {
        return parse_flat_attr_bonuses_from_raw(raw_text).1;
    }
    if key == "int" || key == "explicit.stat_328541901" {
        return parse_flat_attr_bonuses_from_raw(raw_text).2;
    }
    let mut total = 0.0_f64;
    for line in raw_text.lines() {
        let t = line.trim();
        let lo = t.to_ascii_lowercase();
        if lo.starts_with("requires")
            || lo.starts_with("rarity:")
            || lo.starts_with("item ")
            || lo.contains("minion")
            || lo.contains("allies")
            || lo.contains("maximum fire")
            || lo.contains("maximum cold")
            || lo.contains("maximum lightning")
            || lo.contains("maximum chaos")
            || lo.contains("maximum all")
        {
            continue;
        }
        match key.as_str() {
            "spirit" | "explicit.stat_3981240776" => {
                if let Some(caps) = FLAT_SPIRIT_RE.captures(t) {
                    if let Ok(v) = caps[1].parse::<f64>() {
                        total += v;
                    }
                } else if lo.starts_with("spirit:") {
                    if let Some(num) = t.split(':').nth(1).and_then(|s| s.split_whitespace().next()) {
                        if let Ok(v) = num.parse::<f64>() {
                            total += v;
                        }
                    }
                }
            }
            "fire_res" | "explicit.stat_3372524247" => {
                if let Some(c) = ELE_ALL_RES_RE.captures(t) {
                    total += c[1].parse::<f64>().unwrap_or(0.0);
                } else if let Some(c) = ELE_FIRE_RES_RE.captures(t) {
                    total += c[1].parse::<f64>().unwrap_or(0.0);
                } else if let Some(c) = DUAL_RES_RE.captures(t) {
                    if c[2].eq_ignore_ascii_case("fire") || c[3].eq_ignore_ascii_case("fire") {
                        total += c[1].parse::<f64>().unwrap_or(0.0);
                    }
                }
            }
            "cold_res" | "explicit.stat_4220027924" => {
                if let Some(c) = ELE_ALL_RES_RE.captures(t) {
                    total += c[1].parse::<f64>().unwrap_or(0.0);
                } else if let Some(c) = ELE_COLD_RES_RE.captures(t) {
                    total += c[1].parse::<f64>().unwrap_or(0.0);
                } else if let Some(c) = DUAL_RES_RE.captures(t) {
                    if c[2].eq_ignore_ascii_case("cold") || c[3].eq_ignore_ascii_case("cold") {
                        total += c[1].parse::<f64>().unwrap_or(0.0);
                    }
                }
            }
            "light_res" | "explicit.stat_1671376347" => {
                if let Some(c) = ELE_ALL_RES_RE.captures(t) {
                    total += c[1].parse::<f64>().unwrap_or(0.0);
                } else if let Some(c) = ELE_LIGHT_RES_RE.captures(t) {
                    total += c[1].parse::<f64>().unwrap_or(0.0);
                } else if let Some(c) = DUAL_RES_RE.captures(t) {
                    if c[2].eq_ignore_ascii_case("lightning") || c[3].eq_ignore_ascii_case("lightning") {
                        total += c[1].parse::<f64>().unwrap_or(0.0);
                    }
                }
            }
            "chaos_res" | "explicit.stat_2923486259" => {
                if let Some(c) = CHAOS_RES_RE.captures(t) {
                    total += c[1].parse::<f64>().unwrap_or(0.0);
                } else if let Some(c) = DUAL_RES_RE.captures(t) {
                    if c[2].eq_ignore_ascii_case("chaos") || c[3].eq_ignore_ascii_case("chaos") {
                        total += c[1].parse::<f64>().unwrap_or(0.0);
                    }
                }
            }
            _ => {}
        }
    }
    total
}

fn slot_is_unique(sheet: &PobCharacterSheet, slot: &str) -> bool {
    sheet
        .equipped_slots
        .get(slot)
        .map(|s| s.rarity.eq_ignore_ascii_case("UNIQUE"))
        .unwrap_or(false)
}

fn slot_is_attack_weapon(sheet: &PobCharacterSheet, slot: &str) -> bool {
    if let Some(eq) = sheet.equipped_slots.get(slot) {
        if eq.item_type.eq_ignore_ascii_case("Staff") {
            return eq.sub_type.eq_ignore_ascii_case("Warstaff");
        }
        return !matches!(
            eq.item_type.as_str(),
            "Wand" | "Wands" | "Sceptre" | "Focus" | "Shield" | "Tower Shield" | "Crest Shield" | "Targe" | "Buckler"
        );
    }
    false
}

/// Ranks candidate fix slots per-build:
/// 1) Empty slots first, then Rare/Magic slots BEFORE Unique slots (so clicking Fix never suggests
///    replacing a build-enabling Unique when a Rare slot is available).
/// 2) Within Rare slots, prefer slots contributing LESS of `stat_key` right now (replacing a slot
///    with 0% Fire Res needs only `+deficit`, whereas replacing a 40% Fire Res Boots needs `+56%`!).
/// 3) Tie-break by caller preference order (typically Rings/Belt before expensive Boots/Amulet).
fn rank_fix_slots(
    sheet: &PobCharacterSheet,
    equipped_gear_raw: Option<&BTreeMap<String, String>>,
    candidates: &[&str],
    stat_key: Option<&str>,
) -> Vec<String> {
    let mut scored: Vec<(u8, i64, usize, String)> = candidates
        .iter()
        .enumerate()
        .map(|(idx, &slot)| {
            let is_empty = !sheet.equipped_slots.contains_key(slot)
                && lookup_equipped_raw(equipped_gear_raw, slot).is_none();
            let is_uniq = slot_is_unique(sheet, slot);
            let tier: u8 = if is_empty {
                0
            } else if is_uniq {
                2
            } else {
                1
            };
            let cur_val = stat_key
                .and_then(|sk| {
                    lookup_equipped_raw(equipped_gear_raw, slot)
                        .map(|raw| parse_slot_stat_contribution(raw, sk))
                })
                .unwrap_or(0.0);
            // Bucket existing stat contribution in steps of 8 so tiny differences preserve slot preference
            let cur_bucket = (cur_val / 8.0).round() as i64;
            (tier, cur_bucket, idx, slot.to_string())
        })
        .collect();
    scored.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)).then_with(|| a.2.cmp(&b.2)));
    scored.into_iter().map(|x| x.3).collect()
}

/// Parses total `% increased Movement Speed` (ignoring movement speed penalty lines)
/// from an item's raw PoE 2 / PoB2 text.
pub fn parse_boots_move_speed_pct(raw_text: &str) -> f64 {
    let mut total = 0.0_f64;
    for line in raw_text.lines() {
        let lo = line.to_ascii_lowercase();
        if lo.contains("penalty") || lo.contains("minion") || lo.contains("allies") {
            continue;
        }
        if let Some(caps) = BOOTS_MS_RE.captures(line) {
            if let Ok(v) = caps[1].parse::<f64>() {
                if v.is_finite() && v > 0.0 {
                    total += v;
                }
            }
        }
    }
    total
}

/// Parses flat `+N` Strength / Dexterity / Intelligence / All Attributes bonuses contributed
/// by an equipped slot's raw item text (used as fallback when Lua `slot_free_*` is absent).
pub fn parse_flat_attr_bonuses_from_raw(raw_text: &str) -> (f64, f64, f64) {
    let mut add_str = 0.0_f64;
    let mut add_dex = 0.0_f64;
    let mut add_int = 0.0_f64;
    for line in raw_text.lines() {
        let t = line.trim();
        let lo = t.to_ascii_lowercase();
        if lo.starts_with("requires")
            || lo.starts_with("rarity:")
            || lo.starts_with("item ")
            || lo.contains("per ")
            || lo.contains("requirement")
        {
            continue;
        }
        if let Some(caps) = FLAT_ALL_ATTR_RE.captures(t) {
            if let Ok(v) = caps[1].parse::<f64>() {
                add_str += v;
                add_dex += v;
                add_int += v;
            }
            continue;
        }
        if let Some(caps) = FLAT_DUAL_ATTR_RE.captures(t) {
            if let Ok(v) = caps[1].parse::<f64>() {
                for idx in [2, 3] {
                    match caps[idx].to_ascii_lowercase().as_str() {
                        "strength" => add_str += v,
                        "dexterity" => add_dex += v,
                        "intelligence" => add_int += v,
                        _ => {}
                    }
                }
            }
            continue;
        }
        if let Some(caps) = FLAT_SINGLE_ATTR_RE.captures(t) {
            if let Ok(v) = caps[1].parse::<f64>() {
                match caps[2].to_ascii_lowercase().as_str() {
                    "strength" => add_str += v,
                    "dexterity" => add_dex += v,
                    "intelligence" => add_int += v,
                    _ => {}
                }
            }
        }
    }
    (add_str, add_dex, add_int)
}

fn slot_has_attr_requirements(sheet: &PobCharacterSheet, slot: &str) -> bool {
    let lo = slot.trim().to_ascii_lowercase();
    if lo.starts_with("ring")
        || lo == "amulet"
        || lo == "belt"
        || lo == "jewel"
        || lo.starts_with("jewel ")
        || lo.starts_with("flask")
        || lo.starts_with("charm")
    {
        return false;
    }
    if lo == "weapon 2" || lo == "weapon 2 swap" {
        if let Some(eq) = sheet.equipped_slots.get(slot) {
            if eq.item_type.eq_ignore_ascii_case("Quiver") {
                return false;
            }
        }
    }
    matches!(
        lo.as_str(),
        "weapon 1"
            | "weapon 1 swap"
            | "weapon 2"
            | "weapon 2 swap"
            | "helmet"
            | "body armour"
            | "gloves"
            | "boots"
    )
}

fn slot_is_weapon_for_req_mult(sheet: &PobCharacterSheet, slot: &str) -> bool {
    let lo = slot.trim().to_ascii_lowercase();
    if lo == "weapon 1" || lo == "weapon 1 swap" {
        return true;
    }
    if lo == "weapon 2" || lo == "weapon 2 swap" {
        if let Some(eq) = sheet.equipped_slots.get(slot) {
            let t = eq.item_type.as_str();
            return !matches!(
                t,
                "Shield" | "Tower Shield" | "Crest Shield" | "Targe" | "Buckler" | "Focus" | "Quiver"
            );
        }
    }
    false
}

fn slot_is_melee_weapon(sheet: &PobCharacterSheet, slot: &str) -> bool {
    if !slot_is_weapon_for_req_mult(sheet, slot) {
        return false;
    }
    if let Some(eq) = sheet.equipped_slots.get(slot) {
        if eq.item_type.eq_ignore_ascii_case("Staff") {
            return eq.sub_type.eq_ignore_ascii_case("Warstaff");
        }
        return !matches!(
            eq.item_type.as_str(),
            "Bow"
                | "Crossbow"
                | "Wand"
                | "Wands"
                | "Sceptre"
                | "Trap"
                | "Quiver"
                | "Focus"
                | "Shield"
                | "Tower Shield"
                | "Crest Shield"
                | "Targe"
                | "Buckler"
        );
    }
    // Empty Weapon 1 with `str_satisfies_melee` active: treat as melee weapon slot
    true
}

fn ele_res_target(level: u32, max_cap: i64) -> i64 {
    if level >= 65 {
        max_cap.max(75)
    } else if level >= 45 {
        50
    } else {
        30
    }
}

fn chaos_res_target(level: u32) -> Option<i64> {
    if level >= 75 {
        Some(50)
    } else if level >= 60 {
        Some(25)
    } else {
        None
    }
}

fn severity_rank(sev: &str) -> u8 {
    match sev {
        "critical" => 3,
        "high" => 2,
        "medium" => 1,
        _ => 0,
    }
}

fn lookup_equipped_raw<'a>(
    equipped_gear_raw: Option<&'a BTreeMap<String, String>>,
    slot: &str,
) -> Option<&'a str> {
    let map = equipped_gear_raw?;
    if let Some(v) = map.get(slot) {
        return Some(v.as_str());
    }
    let lo = slot.to_ascii_lowercase();
    for (k, v) in map {
        if k.eq_ignore_ascii_case(slot)
            || (lo == "body armour" && k.eq_ignore_ascii_case("BodyArmour"))
            || (lo == "weapon 1" && k.eq_ignore_ascii_case("Weapon"))
            || (lo == "weapon 2" && k.eq_ignore_ascii_case("Weapon2"))
        {
            return Some(v.as_str());
        }
    }
    None
}

/// Computes safe Trade 2 requirement ceilings (`lvl_max`, `str_max`, `dex_max`, `int_max`)
/// for a target slot, honoring `slot_free_*` from Lua, `weapon_attr_req_mult` / `item_attr_req_mult`,
/// `ignore_attr_req`, and `str_satisfies_melee`, while NEVER emitting attribute req ceilings
/// on Rings, Amulets, Belts, Jewels, Flasks, or Charms.
pub fn compute_safe_slot_attr_ceilings(
    sheet: &PobCharacterSheet,
    slot: &str,
    slot_free_str: Option<f64>,
    slot_free_dex: Option<f64>,
    slot_free_int: Option<f64>,
    max_req_level: Option<u32>,
) -> SlotAttrCeilings {
    compute_safe_slot_attr_ceilings_with_raw(
        sheet,
        slot,
        slot_free_str,
        slot_free_dex,
        slot_free_int,
        max_req_level,
        None,
    )
}

/// Extended variant of [`compute_safe_slot_attr_ceilings`] that also subtracts flat
/// `+Str/+Dex/+Int/+All Attributes` parsed from the currently equipped slot's raw text
/// when Lua `slot_free_*` was not computed.
pub fn compute_safe_slot_attr_ceilings_with_raw(
    sheet: &PobCharacterSheet,
    slot: &str,
    slot_free_str: Option<f64>,
    slot_free_dex: Option<f64>,
    slot_free_int: Option<f64>,
    max_req_level: Option<u32>,
    equipped_slot_raw: Option<&str>,
) -> SlotAttrCeilings {
    let lvl_max = max_req_level.filter(|&l| l > 0 && l < 100);

    if !slot_has_attr_requirements(sheet, slot) {
        return SlotAttrCeilings {
            lvl_max,
            str_max: None,
            dex_max: None,
            int_max: None,
            note: None,
        };
    }

    if sheet.metrics.ignore_attr_req {
        return SlotAttrCeilings {
            lvl_max,
            str_max: None,
            dex_max: None,
            int_max: None,
            note: Some("Attribute requirements ignored by build".to_string()),
        };
    }

    let (slot_s, slot_d, slot_i) = equipped_slot_raw
        .map(parse_flat_attr_bonuses_from_raw)
        .unwrap_or((0.0, 0.0, 0.0));

    let has_any_sheet_attr =
        sheet.metrics.str > 0 || sheet.metrics.dex > 0 || sheet.metrics.intel > 0;
    let has_any_free =
        slot_free_str.is_some() || slot_free_dex.is_some() || slot_free_int.is_some();
    if !has_any_sheet_attr && !has_any_free {
        return SlotAttrCeilings {
            lvl_max,
            str_max: None,
            dex_max: None,
            int_max: None,
            note: None,
        };
    }

    let avail_str = slot_free_str
        .filter(|v| v.is_finite())
        .unwrap_or_else(|| (sheet.metrics.str as f64 - slot_s).max(0.0))
        .max(0.0);
    let avail_dex = slot_free_dex
        .filter(|v| v.is_finite())
        .unwrap_or_else(|| (sheet.metrics.dex as f64 - slot_d).max(0.0))
        .max(0.0);
    let avail_int = slot_free_int
        .filter(|v| v.is_finite())
        .unwrap_or_else(|| (sheet.metrics.intel as f64 - slot_i).max(0.0))
        .max(0.0);

    let is_weapon = slot_is_weapon_for_req_mult(sheet, slot);
    let raw_mult = if is_weapon {
        sheet.metrics.weapon_attr_req_mult
    } else {
        sheet.metrics.item_attr_req_mult
    };
    let mult = if raw_mult.is_finite() && raw_mult > 0.01 {
        raw_mult
    } else {
        1.0
    };

    let str_c = (avail_str / mult).floor().clamp(0.0, 9999.0) as u32;
    let dex_c = (avail_dex / mult).floor().clamp(0.0, 9999.0) as u32;
    let int_c = (avail_int / mult).floor().clamp(0.0, 9999.0) as u32;

    let mut note_parts: Vec<String> = Vec::new();
    let (final_str, final_dex, final_int) =
        if sheet.metrics.str_satisfies_melee && slot_is_melee_weapon(sheet, slot) {
            note_parts.push("Strength satisfies melee weapon Dex/Int requirements".to_string());
            (Some(str_c), Some(dex_c.max(str_c)), Some(int_c.max(str_c)))
        } else {
            (Some(str_c), Some(dex_c), Some(int_c))
        };

    if (mult - 1.0).abs() > 0.01 {
        note_parts.push(format!("Adjusted for {:.2}x requirement multiplier", mult));
    }

    SlotAttrCeilings {
        lvl_max,
        str_max: final_str.filter(|&v| v > 0),
        dex_max: final_dex.filter(|&v| v > 0),
        int_max: final_int.filter(|&v| v > 0),
        note: (!note_parts.is_empty()).then(|| note_parts.join("; ")),
    }
}

/// Pure deterministic build-health diagnosis over a `PobCharacterSheet` (all 10 PoE 2 1.0 classes).
pub fn diagnose_build_issues(sheet: &PobCharacterSheet) -> BuildDiagnosis {
    diagnose_build_issues_with_gear(sheet, None)
}

/// Extended diagnosis accepting optional equipped-gear raw text (for exact Boots `% increased Movement Speed`
/// and per-slot attribute bonus subtraction on default ceilings).
pub fn diagnose_build_issues_with_gear(
    sheet: &PobCharacterSheet,
    equipped_gear_raw: Option<&BTreeMap<String, String>>,
) -> BuildDiagnosis {
    let m = &sheet.metrics;
    let lvl = sheet.level;
    let mut issues: Vec<BuildIssue> = Vec::new();

    // 1. Elemental Resistances (Fire / Cold / Lightning) — prefer Ring/Belt/Gloves/Helmet/Boots
    // ranked per-build (non-Unique + lowest existing resistance contribution first!)
    const ELE_CAND_SLOTS: &[&str] = &["Ring 1", "Ring 2", "Belt", "Helmet", "Gloves", "Boots"];
    for (id, name, cur, cap, stat_id, term, stat_key) in [
        (
            "res_fire",
            "Fire Resistance",
            m.fire_res,
            m.fire_res_max,
            "explicit.stat_3372524247",
            "fire res",
            "fire_res",
        ),
        (
            "res_cold",
            "Cold Resistance",
            m.cold_res,
            m.cold_res_max,
            "explicit.stat_4220027924",
            "cold res",
            "cold_res",
        ),
        (
            "res_light",
            "Lightning Resistance",
            m.light_res,
            m.light_res_max,
            "explicit.stat_1671376347",
            "lightning res",
            "light_res",
        ),
    ] {
        let target = ele_res_target(lvl, cap);
        let deficit = (target - cur) as f64;
        if deficit > 0.0 {
            let severity = if deficit >= 15.0 { "critical" } else { "high" };
            let min_roll = deficit.min(35.0);
            let ranked_slots = rank_fix_slots(sheet, equipped_gear_raw, ELE_CAND_SLOTS, Some(stat_key));
            issues.push(BuildIssue {
                id: id.to_string(),
                severity: severity.to_string(),
                kind: "resist".to_string(),
                label: format!("{} Uncapped ({}% / {}%)", name, cur, target),
                detail: format!(
                    "Missing {:.0}% {} (currently {}%, target {}% at Lv {}).",
                    deficit, name, cur, target, lvl
                ),
                deficit_val: deficit,
                recommended_slots: ranked_slots,
                goal_mode: "cap_resists".to_string(),
                suggested_min_spirit: None,
                suggested_mods: vec![ShopperWantedMod {
                    stat_id: stat_id.to_string(),
                    label: name.replace("Resistance", "Res"),
                    min: Some(min_roll),
                    max: None,
                    raw_term: term.to_string(),
                }],
            });
        }
    }

    // 2. Chaos Resistance (SKIP if Chaos Inoculation, Chaos Res >= 100%, or within 4% of soft target)
    const CHAOS_CAND_SLOTS: &[&str] = &["Ring 1", "Ring 2", "Belt", "Helmet", "Boots"];
    if !m.is_chaos_inoculation && m.chaos_res < 100 {
        if let Some(target) = chaos_res_target(lvl) {
            if m.chaos_res < target && (m.chaos_res < 0 || (target - m.chaos_res) >= 5) {
                let deficit = (target - m.chaos_res) as f64;
                let severity = if m.chaos_res < 0 { "high" } else { "medium" };
                let ranked_slots =
                    rank_fix_slots(sheet, equipped_gear_raw, CHAOS_CAND_SLOTS, Some("chaos_res"));
                issues.push(BuildIssue {
                    id: "res_chaos".to_string(),
                    severity: severity.to_string(),
                    kind: "chaos_res".to_string(),
                    label: format!("Chaos Resistance Low ({}% / {}%)", m.chaos_res, target),
                    detail: format!(
                        "Missing {:.0}% Chaos Resistance (currently {}%, target {}% at Lv {}).",
                        deficit, m.chaos_res, target, lvl
                    ),
                    deficit_val: deficit,
                    recommended_slots: ranked_slots,
                    goal_mode: "cap_resists".to_string(),
                    suggested_min_spirit: None,
                    suggested_mods: vec![ShopperWantedMod {
                        stat_id: "explicit.stat_2923486259".to_string(),
                        label: "Chaos Res".to_string(),
                        min: Some(deficit.min(25.0)),
                        max: None,
                        raw_term: "chaos res".to_string(),
                    }],
                });
            }
        } else if m.chaos_res < 0 {
            let deficit = (-m.chaos_res) as f64;
            let ranked_slots =
                rank_fix_slots(sheet, equipped_gear_raw, CHAOS_CAND_SLOTS, Some("chaos_res"));
            issues.push(BuildIssue {
                id: "res_chaos".to_string(),
                severity: "high".to_string(),
                kind: "chaos_res".to_string(),
                label: format!("Negative Chaos Resistance ({}%)", m.chaos_res),
                detail: format!(
                    "Chaos Resistance is {}% (bring to at least 0%).",
                    m.chaos_res
                ),
                deficit_val: deficit,
                recommended_slots: ranked_slots,
                goal_mode: "cap_resists".to_string(),
                suggested_min_spirit: None,
                suggested_mods: vec![ShopperWantedMod {
                    stat_id: "explicit.stat_2923486259".to_string(),
                    label: "Chaos Res".to_string(),
                    min: Some(deficit.min(20.0)),
                    max: None,
                    raw_term: "chaos res".to_string(),
                }],
            });
        }
    }

    // 3. Attributes (Str / Dex / Int) — respecting ignore_attr_req, gem_highest_attr, str_satisfies_melee
    if !m.ignore_attr_req {
        const ATTR_CAND_SLOTS: &[&str] = &["Ring 1", "Ring 2", "Amulet", "Belt", "Gloves"];
        let highest_attr = m.str.max(m.dex).max(m.intel);
        let has_melee_wep = slot_is_melee_weapon(sheet, "Weapon 1");

        for (short, name, have, req, stat_id) in [
            ("str", "Strength", m.str, m.req_str, "explicit.stat_4080418644"),
            ("dex", "Dexterity", m.dex, m.req_dex, "explicit.stat_3261801346"),
            ("int", "Intelligence", m.intel, m.req_int, "explicit.stat_328541901"),
        ] {
            if req <= 0 {
                continue;
            }
            let effective_have = if m.gem_highest_attr {
                have.max(highest_attr)
            } else if m.str_satisfies_melee && short != "str" && has_melee_wep {
                have.max(m.str)
            } else {
                have
            };
            if effective_have < req {
                let deficit = (req - effective_have) as f64;
                let ranked_slots =
                    rank_fix_slots(sheet, equipped_gear_raw, ATTR_CAND_SLOTS, Some(short));
                issues.push(BuildIssue {
                    id: format!("attr_{short}"),
                    severity: "critical".to_string(),
                    kind: "attr_deficit".to_string(),
                    label: format!("{} Deficit ({}/{})", name, have, req),
                    detail: format!(
                        "Short {:.0} {} ({} have vs {} required).",
                        deficit, name, have, req
                    ),
                    deficit_val: deficit,
                    recommended_slots: ranked_slots,
                    goal_mode: "auto_fix".to_string(),
                    suggested_min_spirit: None,
                    suggested_mods: vec![ShopperWantedMod {
                        stat_id: stat_id.to_string(),
                        label: format!("+{}", name),
                        min: Some(deficit.min(35.0)),
                        max: None,
                        raw_term: short.to_string(),
                    }],
                });
            } else if effective_have - req <= 10 {
                let headroom = effective_have - req;
                let deficit = (11 - headroom).max(1) as f64;
                let ranked_slots =
                    rank_fix_slots(sheet, equipped_gear_raw, ATTR_CAND_SLOTS, Some(short));
                issues.push(BuildIssue {
                    id: format!("attr_tight_{short}"),
                    severity: "high".to_string(),
                    kind: "attr_tight".to_string(),
                    label: format!("Tight {} ({}/{})", name, have, req),
                    detail: format!(
                        "Only +{} {} headroom ({}/{}); gear swaps without {} risk bricking requirements.",
                        headroom, name, have, req, name
                    ),
                    deficit_val: deficit,
                    recommended_slots: ranked_slots,
                    goal_mode: "auto_fix".to_string(),
                    suggested_min_spirit: None,
                    suggested_mods: vec![ShopperWantedMod {
                        stat_id: stat_id.to_string(),
                        label: format!("+{}", name),
                        min: Some(15.0),
                        max: None,
                        raw_term: short.to_string(),
                    }],
                });
            }
        }
    }

    // 4. Spirit (`spirit_unreserved_strict`) — ONLY recommend Weapon 2 when holding a Sceptre
    // (Focuses cannot roll +Spirit and 2H Staves lock Weapon 2!)
    let reserves_spirit = m.spirit_reserved_strict > 0
        || (m.spirit > 0 && m.spirit_unreserved < m.spirit)
        || m.spirit_unreserved_strict < 0;
    if m.spirit_unreserved_strict < 0 || (reserves_spirit && m.spirit_unreserved_strict <= 10) {
        let mut spirit_cands: Vec<&str> = vec!["Amulet", "Body Armour"];
        let wep2 = sheet.equipped_slots.get("Weapon 2");
        let has_sceptre_offhand = wep2
            .map(|s| s.item_type.eq_ignore_ascii_case("Sceptre"))
            .unwrap_or(false);
        let empty_caster_offhand = wep2.is_none()
            && !sheet.weapon_2_locked
            && matches!(sheet.class_name.as_str(), "Witch" | "Sorceress" | "Druid");
        let has_sceptre_main = sheet
            .equipped_slots
            .get("Weapon 1")
            .map(|s| s.item_type.eq_ignore_ascii_case("Sceptre"))
            .unwrap_or(false);
        if has_sceptre_offhand || empty_caster_offhand {
            spirit_cands.push("Weapon 2");
        } else if has_sceptre_main {
            spirit_cands.push("Weapon 1");
        }
        let spirit_slots =
            rank_fix_slots(sheet, equipped_gear_raw, &spirit_cands, Some("spirit"));

        if m.spirit_unreserved_strict < 0 {
            let deficit = (-m.spirit_unreserved_strict) as f64;
            let min_sp = (deficit + 15.0).max(30.0);
            issues.push(BuildIssue {
                id: "spirit_deficit".to_string(),
                severity: "critical".to_string(),
                kind: "spirit".to_string(),
                label: format!("Spirit Deficit ({} unreserved)", m.spirit_unreserved_strict),
                detail: format!(
                    "Reserved Spirit exceeds total Spirit by {:.0} ({} unreserved strict).",
                    deficit, m.spirit_unreserved_strict
                ),
                deficit_val: deficit,
                recommended_slots: spirit_slots,
                goal_mode: "fix_spirit".to_string(),
                suggested_min_spirit: Some(min_sp),
                suggested_mods: vec![ShopperWantedMod {
                    stat_id: "explicit.stat_3981240776".to_string(),
                    label: "+Spirit".to_string(),
                    min: Some(min_sp),
                    max: None,
                    raw_term: "spirit".to_string(),
                }],
            });
        } else {
            let deficit = (15 - m.spirit_unreserved_strict).max(1) as f64;
            let min_sp = (deficit + 15.0).max(30.0);
            issues.push(BuildIssue {
                id: "spirit_tight".to_string(),
                severity: "high".to_string(),
                kind: "spirit".to_string(),
                label: format!("Tight Spirit ({} unreserved)", m.spirit_unreserved_strict),
                detail: format!(
                    "Only {} unreserved Spirit remaining (strict reservation).",
                    m.spirit_unreserved_strict
                ),
                deficit_val: deficit,
                recommended_slots: spirit_slots,
                goal_mode: "fix_spirit".to_string(),
                suggested_min_spirit: Some(min_sp),
                suggested_mods: vec![ShopperWantedMod {
                    stat_id: "explicit.stat_3981240776".to_string(),
                    label: "+Spirit".to_string(),
                    min: Some(min_sp),
                    max: None,
                    raw_term: "spirit".to_string(),
                }],
            });
        }
    }

    // 5. Negative Net Life Regen (`life_regen_net < -5.0`)
    // On attack-leech builds (e.g. Blood Rage Cyclone) where active Life Leech far exceeds out-of-combat
    // self-degen, report as `medium` informational rather than hijacking `auto_fix` as CRITICAL!
    if m.life_regen_net.is_finite() && m.life_regen_net < -5.0 {
        let deficit = -m.life_regen_net;
        let leech_covered = m.life_leech_rate.is_finite()
            && m.life_leech_rate > 30.0
            && (m.life_leech_rate >= deficit * 1.5 || deficit <= 60.0);
        let sev = if leech_covered { "medium" } else { "critical" };
        let lbl = if leech_covered {
            format!(
                "Out-of-Combat Life Degen ({:.1}/s; {:.0}/s Leech in combat)",
                m.life_regen_net, m.life_leech_rate
            )
        } else {
            format!("Negative Net Life Regen ({:.1}/s)", m.life_regen_net)
        };
        let detail = if leech_covered {
            format!(
                "Self-degen exceeds passive Life Regen by {:.1}/s out of combat (covered by {:.0}/s Life Leech while hitting).",
                deficit, m.life_leech_rate
            )
        } else {
            format!(
                "Self-degen exceeds Life regeneration by {:.1} Life/sec.",
                deficit
            )
        };
        const REGEN_CAND_SLOTS: &[&str] = &["Ring 1", "Ring 2", "Belt", "Body Armour", "Amulet"];
        let ranked_slots = rank_fix_slots(sheet, equipped_gear_raw, REGEN_CAND_SLOTS, None);
        issues.push(BuildIssue {
            id: "life_regen_negative".to_string(),
            severity: sev.to_string(),
            kind: "life_regen".to_string(),
            label: lbl,
            detail,
            deficit_val: if leech_covered { deficit * 0.25 } else { deficit },
            recommended_slots: ranked_slots,
            goal_mode: "fix_sustain".to_string(),
            suggested_min_spirit: None,
            suggested_mods: vec![ShopperWantedMod {
                stat_id: "explicit.stat_3325883026".to_string(),
                label: "Life Regen".to_string(),
                min: Some(deficit.min(40.0).ceil()),
                max: None,
                raw_term: "life regen".to_string(),
            }],
        });
    }

    // 6. Mana Sustain (`mana_sustain_net < -8.0 && mana_cost_per_sec > 5.0`, skip Blood Magic / mana <= 0)
    // Physical/hybrid attacks -> Mana Leech (explicit.stat_707457662);
    // Pure-elemental attacks (Crossbow/Bow) -> Mana on Kill (explicit.stat_1368271171);
    // Casters -> Mana Regen (explicit.stat_789117908)!
    if m.mana > 0
        && m.mana_cost_per_sec.is_finite()
        && m.mana_sustain_net.is_finite()
        && m.mana_cost_per_sec > 5.0
        && m.mana_sustain_net < -8.0
    {
        let deficit = -m.mana_sustain_net;
        let is_attack_build = !m.is_minion_dps && slot_is_attack_weapon(sheet, "Weapon 1");
        let is_pure_ele_attack = is_attack_build && m.ele_dps_share >= 0.85;
        let mana_cands: &[&str] = if is_attack_build {
            &["Ring 1", "Ring 2", "Gloves", "Amulet"]
        } else {
            &["Ring 1", "Ring 2", "Amulet", "Gloves"]
        };
        let ranked_slots = rank_fix_slots(sheet, equipped_gear_raw, mana_cands, None);
        let (suggested_mod, detail) = if is_attack_build && !is_pure_ele_attack {
            (
                ShopperWantedMod {
                    stat_id: "explicit.stat_707457662".to_string(),
                    label: "Mana Leech".to_string(),
                    min: Some(3.0),
                    max: None,
                    raw_term: "mana leech".to_string(),
                },
                format!(
                    "Main attack spends {:.1} Mana/s vs {:.1}/s recovery ({:.1}/s net deficit) — Physical Mana Leech on Rings/Gloves solves sustain.",
                    m.mana_cost_per_sec, m.boss_mana_recovery, m.mana_sustain_net
                ),
            )
        } else if is_pure_ele_attack {
            (
                ShopperWantedMod {
                    stat_id: "explicit.stat_1368271171".to_string(),
                    label: "Mana on Kill".to_string(),
                    min: Some(15.0),
                    max: None,
                    raw_term: "mana on kill".to_string(),
                },
                format!(
                    "Pure-elemental attack spends {:.1} Mana/s vs {:.1}/s recovery ({:.1}/s net deficit) — sustain via Mana on Kill, Mana Cost Efficiency, or Mana Flask.",
                    m.mana_cost_per_sec, m.boss_mana_recovery, m.mana_sustain_net
                ),
            )
        } else {
            (
                ShopperWantedMod {
                    stat_id: "explicit.stat_789117908".to_string(),
                    label: "Mana Regen".to_string(),
                    min: Some(30.0),
                    max: None,
                    raw_term: "mana regen".to_string(),
                },
                format!(
                    "Main skill spends {:.1} Mana/s vs {:.1}/s recovery ({:.1}/s net deficit).",
                    m.mana_cost_per_sec, m.boss_mana_recovery, m.mana_sustain_net
                ),
            )
        };
        issues.push(BuildIssue {
            id: "mana_sustain".to_string(),
            severity: "high".to_string(),
            kind: "mana_sustain".to_string(),
            label: format!("Mana Drain ({:.1}/s net)", m.mana_sustain_net),
            detail,
            deficit_val: deficit,
            recommended_slots: ranked_slots,
            goal_mode: "fix_sustain".to_string(),
            suggested_min_spirit: None,
            suggested_mods: vec![suggested_mod],
        });
    }

    // 7. Boots Movement Speed (inspect equipped Boots raw text, falling back to metrics.move_speed_pct)
    let boots_raw = lookup_equipped_raw(equipped_gear_raw, "Boots");
    let has_boots_equipped =
        boots_raw.is_some() || sheet.equipped_slots.contains_key("Boots");
    if has_boots_equipped {
        let boots_ms = match boots_raw {
            Some(raw) => parse_boots_move_speed_pct(raw),
            None => m.move_speed_pct.max(0.0),
        };
        let target_ms = if lvl >= 65 { 30.0 } else { 20.0 };
        let ms_sev = if boots_ms <= 0.01 {
            Some("critical")
        } else if (lvl >= 65 && boots_ms < 25.0) || (lvl >= 30 && boots_ms < 15.0) {
            Some("high")
        } else {
            None
        };
        if let Some(sev) = ms_sev {
            let deficit = (target_ms - boots_ms).max(5.0);
            issues.push(BuildIssue {
                id: "boots_ms".to_string(),
                severity: sev.to_string(),
                kind: "move_speed".to_string(),
                label: format!("Boots Movement Speed {:.0}%", boots_ms),
                detail: format!(
                    "Equipped Boots have {:.0}% Movement Speed (target >= {:.0}% at Lv {}).",
                    boots_ms, target_ms, lvl
                ),
                deficit_val: deficit,
                recommended_slots: vec!["Boots".to_string()],
                goal_mode: "auto_fix".to_string(),
                suggested_min_spirit: None,
                suggested_mods: vec![ShopperWantedMod {
                    stat_id: "explicit.stat_2250533757".to_string(),
                    label: "Move Speed".to_string(),
                    min: Some(target_ms),
                    max: None,
                    raw_term: "move speed".to_string(),
                }],
            });
        }
    }

    // 8. Hit Chance (attack skill with 0 < hit_chance < 95)
    if !m.is_minion_dps && m.hit_chance.is_finite() && m.hit_chance > 0.0 && m.hit_chance < 95.0 {
        let deficit = (100.0 - m.hit_chance).max(1.0);
        const ACC_CAND_SLOTS: &[&str] = &["Ring 1", "Ring 2", "Gloves", "Helmet", "Weapon 1"];
        let ranked_slots = rank_fix_slots(sheet, equipped_gear_raw, ACC_CAND_SLOTS, None);
        issues.push(BuildIssue {
            id: "hit_chance".to_string(),
            severity: "high".to_string(),
            kind: "accuracy".to_string(),
            label: format!("Low Hit Chance ({:.1}%)", m.hit_chance),
            detail: format!(
                "Attack Hit Chance is {:.1}% (below 95% threshold).",
                m.hit_chance
            ),
            deficit_val: deficit,
            recommended_slots: ranked_slots,
            goal_mode: "dps".to_string(),
            suggested_min_spirit: None,
            suggested_mods: vec![ShopperWantedMod {
                stat_id: "explicit.stat_803737631".to_string(),
                label: "Accuracy".to_string(),
                min: Some(150.0),
                max: None,
                raw_term: "accuracy".to_string(),
            }],
        });
    }

    // 9. Life / ES Pool & Worst Max Hit Type at Lv >= 70
    let total_pool = m.life.saturating_add(m.energy_shield);
    let low_pool = total_pool > 0 && total_pool < 2200;
    let low_max_hit = m.worst_max_hit > 0 && m.worst_max_hit < 4500;
    if lvl >= 70 && (low_pool || low_max_hit) {
        let pool_def = if low_pool {
            (2200 - total_pool) as f64 / 100.0
        } else {
            (4500 - m.worst_max_hit) as f64 / 200.0
        };
        let prefer_es = m.is_chaos_inoculation || m.energy_shield > m.life;
        let suggested_mod = if prefer_es {
            ShopperWantedMod {
                stat_id: "explicit.stat_4052037485".to_string(),
                label: "Energy Shield".to_string(),
                min: Some(80.0),
                max: None,
                raw_term: "energy shield".to_string(),
            }
        } else {
            ShopperWantedMod {
                stat_id: "explicit.stat_3299347043".to_string(),
                label: "+Max Life".to_string(),
                min: Some(70.0),
                max: None,
                raw_term: "life".to_string(),
            }
        };
        let worst_type = if !m.worst_max_hit_type.trim().is_empty() {
            m.worst_max_hit_type.trim()
        } else {
            "Worst"
        };
        let ehp_label = if !low_pool && low_max_hit {
            format!(
                "Low {} Max Hit ({} / Pool {})",
                worst_type, m.worst_max_hit, total_pool
            )
        } else {
            format!(
                "Low Life+ES Pool ({} / {} Hit {})",
                total_pool, worst_type, m.worst_max_hit
            )
        };
        const EHP_CAND_SLOTS: &[&str] = &["Body Armour", "Helmet", "Boots", "Belt", "Ring 1", "Ring 2"];
        let ranked_slots = rank_fix_slots(sheet, equipped_gear_raw, EHP_CAND_SLOTS, None);
        issues.push(BuildIssue {
            id: "ehp_pool".to_string(),
            severity: "high".to_string(),
            kind: "ehp_pool".to_string(),
            label: ehp_label,
            detail: format!(
                "Combined Life+ES is {} and weakest hit channel is {} Max Hit ({}) at Lv {}.",
                total_pool, worst_type, m.worst_max_hit, lvl
            ),
            deficit_val: pool_def.max(1.0),
            recommended_slots: ranked_slots,
            goal_mode: "survival".to_string(),
            suggested_min_spirit: None,
            suggested_mods: vec![suggested_mod],
        });
    }

    // 10. Free/Cheap High-ROI Check: Unanointed Non-Corrupted Amulet (Lv >= 50)
    if lvl >= 50 {
        if let Some(am_raw) = lookup_equipped_raw(equipped_gear_raw, "Amulet") {
            let am_lo = am_raw.to_ascii_lowercase();
            let has_anoint = am_lo.contains("allocates ");
            let is_corrupted = am_raw.lines().any(|l| l.trim().eq_ignore_ascii_case("corrupted"));
            if !has_anoint && !is_corrupted && am_raw.lines().count() >= 4 {
                issues.push(BuildIssue {
                    id: "amulet_no_anoint".to_string(),
                    severity: "high".to_string(),
                    kind: "anoint".to_string(),
                    label: "Amulet Missing Anoint (Free DPS/eHP)".to_string(),
                    detail: "Equipped Amulet has no Distilled Emotion Anoint — instilling a notable grants free DPS/eHP without replacing gear.".to_string(),
                    deficit_val: 12.0,
                    recommended_slots: vec!["Amulet".to_string()],
                    goal_mode: "augments".to_string(),
                    suggested_min_spirit: None,
                    suggested_mods: Vec::new(),
                });
            }
        }
    }

    // Sort: severity (`critical` > `high` > `medium`) then `deficit_val` desc then `id` asc
    issues.sort_by(|a, b| {
        severity_rank(&b.severity)
            .cmp(&severity_rank(&a.severity))
            .then_with(|| {
                b.deficit_val
                    .partial_cmp(&a.deficit_val)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .then_with(|| a.id.cmp(&b.id))
    });

    let mut penalty = 0.0_f64;
    for iss in &issues {
        penalty += match iss.severity.as_str() {
            "critical" => 22.0,
            "high" => 10.0,
            "medium" => 4.0,
            _ => 0.0,
        };
    }
    let health_score = ((100.0 - penalty).clamp(0.0, 100.0) * 10.0).round() / 10.0;
    let top_goal = issues
        .first()
        .map(|i| i.goal_mode.clone())
        .unwrap_or_else(|| "balanced".to_string());

    let mut default_attr_ceilings = BTreeMap::new();
    let default_lvl_cap = (lvl > 0 && lvl < 100).then_some(lvl);
    for slot in [
        "Weapon 1",
        "Weapon 2",
        "Helmet",
        "Body Armour",
        "Gloves",
        "Boots",
    ] {
        let eq_raw = lookup_equipped_raw(equipped_gear_raw, slot);
        let c = compute_safe_slot_attr_ceilings_with_raw(
            sheet,
            slot,
            None,
            None,
            None,
            default_lvl_cap,
            eq_raw,
        );
        default_attr_ceilings.insert(slot.to_string(), c);
    }

    BuildDiagnosis {
        ok: true,
        health_score,
        top_goal,
        issues,
        default_attr_ceilings,
    }
}

/// Evaluates whether a PoB2-simulated market candidate FIXES diagnosed build issues,
/// PASSES cleanly, or BREAKS build requirements / caps (v8.7.0).
#[allow(clippy::too_many_arguments)]
pub fn evaluate_candidate_fixes(
    base_sheet: &PobCharacterSheet,
    base_diag: &BuildDiagnosis,
    slot_name: &str,
    delta: &PobSlotDelta,
    after: &PobOutputMetrics,
    mode_gain_pct: f64,
    fit_ok: bool,
    cand_item_raw: &str,
) -> CandidateFixEvaluation {
    let base = &base_sheet.metrics;
    let lvl = base_sheet.level;
    let mut issues_fixed: Vec<String> = Vec::new();
    let mut issues_broken: Vec<String> = Vec::new();
    let mut fix_bonus = 0.0_f64;

    let has_issue = |id: &str| base_diag.issues.iter().any(|i| i.id == id);

    // 1. Elemental Resistances
    for (id, name, b_res, p_res, cap) in [
        ("res_fire", "Fire Res", base.fire_res, after.fire_res, base.fire_res_max),
        ("res_cold", "Cold Res", base.cold_res, after.cold_res, base.cold_res_max),
        ("res_light", "Light Res", base.light_res, after.light_res, base.light_res_max),
    ] {
        let target = ele_res_target(lvl, cap);
        let gain = p_res - b_res;
        if b_res < target {
            if p_res >= target {
                issues_fixed.push(format!("Caps {name}"));
                fix_bonus += if (target - b_res) >= 15 { 30.0 } else { 18.0 };
            } else if gain >= 10 {
                issues_fixed.push(format!("+{gain}% {name}"));
                fix_bonus += (gain as f64) * 0.6;
            } else if gain <= -10 {
                issues_broken.push(format!("Drops {name} ({gain}%)"));
            }
        } else if p_res < target {
            issues_broken.push(format!("Breaks {name} Cap ({p_res}%/{target}%)"));
        }
        let _ = id;
    }
    if delta.breaks_resist_cap
        && !issues_broken.iter().any(|s| s.contains("Res"))
    {
        issues_broken.push("Breaks Resist Cap".to_string());
    }

    // 2. Chaos Resistance
    if !base.is_chaos_inoculation && !after.is_chaos_inoculation && base.chaos_res < 100 {
        let target = chaos_res_target(lvl).unwrap_or(0);
        let gain = after.chaos_res - base.chaos_res;
        if has_issue("res_chaos") {
            if after.chaos_res >= target {
                issues_fixed.push("Fixes Chaos Res".to_string());
                fix_bonus += 18.0;
            } else if gain >= 10 {
                issues_fixed.push(format!("+{gain}% Chaos Res"));
                fix_bonus += (gain as f64) * 0.45;
            }
        }
        if base.chaos_res >= 0 && after.chaos_res < 0 {
            issues_broken.push(format!("Negative Chaos Res ({}%)", after.chaos_res));
        }
    }

    // 3. Attributes
    if !after.ignore_attr_req {
        let post_high = after.str.max(after.dex).max(after.intel);
        for (short, name, b_have, b_req, p_have, p_req) in [
            ("str", "Str", base.str, base.req_str, after.str, after.req_str),
            ("dex", "Dex", base.dex, base.req_dex, after.dex, after.req_dex),
            ("int", "Int", base.intel, base.req_int, after.intel, after.req_int),
        ] {
            let eff_p_have = if after.gem_highest_attr {
                p_have.max(post_high)
            } else {
                p_have
            };
            let b_head = b_have - b_req;
            let p_head = eff_p_have - p_req;
            if has_issue(&format!("attr_{short}")) {
                if p_head >= 0 {
                    issues_fixed.push(format!("Fixes {name} Deficit"));
                    fix_bonus += 30.0;
                } else if p_head > b_head + 5 {
                    issues_fixed.push(format!("+{} {name}", p_head - b_head));
                    fix_bonus += ((p_head - b_head) as f64) * 0.6;
                }
            } else if has_issue(&format!("attr_tight_{short}")) && p_head >= 15 {
                issues_fixed.push(format!("Clears Tight {name}"));
                fix_bonus += 15.0;
            }
            if p_req > 0 && eff_p_have < p_req && b_head >= 0 {
                issues_broken.push(format!("Breaks {name} Req ({p_have}/{p_req})"));
            }
        }
    }
    if delta.has_attr_blocker
        && !issues_broken.iter().any(|s| s.contains("Req"))
    {
        issues_broken.push("Breaks Attribute Req".to_string());
    }

    // 4. Spirit
    let b_sp = base.spirit_unreserved_strict;
    let p_sp = after.spirit_unreserved_strict;
    if has_issue("spirit_deficit") {
        if p_sp >= 0 {
            issues_fixed.push("Fixes Spirit Deficit".to_string());
            fix_bonus += 32.0;
        } else if p_sp > b_sp + 5 {
            issues_fixed.push(format!("+{} Spirit", p_sp - b_sp));
            fix_bonus += ((p_sp - b_sp) as f64) * 0.65;
        }
    } else if has_issue("spirit_tight") && p_sp >= 20 {
        issues_fixed.push("Fixes Tight Spirit".to_string());
        fix_bonus += 16.0;
    }
    if delta.has_spirit_blocker || (b_sp >= 0 && p_sp < 0) {
        issues_broken.push(format!("Spirit Shortfall ({p_sp})"));
    }

    // 5. Net Life Regen
    if has_issue("life_regen_negative") {
        if after.life_regen_net >= 0.0 {
            issues_fixed.push("Fixes Life Degen".to_string());
            fix_bonus += 28.0;
        } else if after.life_regen_net - base.life_regen_net >= 5.0 {
            let g = after.life_regen_net - base.life_regen_net;
            issues_fixed.push(format!("+{:.0} Life Regen/s", g));
            fix_bonus += g * 0.5;
        }
    } else if base.life_regen_net >= -5.0 && after.life_regen_net < -10.0 {
        issues_broken.push(format!("Causes Life Degen ({:.1}/s)", after.life_regen_net));
    }

    // 6. Mana Sustain
    if base.mana > 0 && has_issue("mana_sustain") {
        if after.mana_sustain_net >= 0.0 {
            issues_fixed.push("Fixes Mana Sustain".to_string());
            fix_bonus += 20.0;
        } else if after.mana_sustain_net - base.mana_sustain_net >= 5.0 {
            let g = after.mana_sustain_net - base.mana_sustain_net;
            issues_fixed.push(format!("+{:.0} Mana/s", g));
            fix_bonus += g * 0.5;
        }
    }
    if delta.has_mana_blocker {
        issues_broken.push("Breaks Mana Sustain".to_string());
    }

    // 7. Boots Movement Speed
    if slot_name.eq_ignore_ascii_case("Boots") {
        let cand_ms = parse_boots_move_speed_pct(cand_item_raw);
        let target_ms = if lvl >= 65 { 25.0 } else { 15.0 };
        if has_issue("boots_ms") {
            if cand_ms >= target_ms || delta.move_speed_delta_pct >= 15.0 {
                let shown = if cand_ms > 0.0 {
                    cand_ms
                } else {
                    delta.move_speed_delta_pct
                };
                issues_fixed.push(format!("Fixes Boots MS ({:.0}%)", shown));
                fix_bonus += 26.0;
            } else if delta.move_speed_delta_pct >= 5.0 {
                issues_fixed.push(format!("+{:.0}% Move Speed", delta.move_speed_delta_pct));
                fix_bonus += delta.move_speed_delta_pct * 0.8;
            }
        }
        if delta.move_speed_delta_pct <= -10.0 {
            issues_broken.push(format!("Loses {:.0}% Move Speed", -delta.move_speed_delta_pct));
        }
    }

    // 8. Hit Chance
    if has_issue("hit_chance") {
        if after.hit_chance >= 95.0 {
            issues_fixed.push(format!("Fixes Hit Chance ({:.0}%)", after.hit_chance));
            fix_bonus += 20.0;
        } else if after.hit_chance - base.hit_chance >= 2.0 {
            issues_fixed.push(format!("+{:.1}% Hit Chance", after.hit_chance - base.hit_chance));
            fix_bonus += 10.0;
        }
    }

    // 9. Life / ES Pool
    if has_issue("ehp_pool") {
        let pool_gain =
            (after.life + after.energy_shield) - (base.life + base.energy_shield);
        if pool_gain >= 80 || delta.worst_max_hit_pct >= 8.0 {
            issues_fixed.push(format!("+{} Life/ES Pool", pool_gain.max(0)));
            fix_bonus += ((pool_gain as f64) * 0.08).clamp(8.0, 20.0);
        }
    }

    // 10. Hard fit blockers
    if delta.disables_main_skill {
        issues_broken.push("Disables Main Skill".to_string());
    }
    if delta.unequips_offhand {
        issues_broken.push("Unequips Offhand".to_string());
    }
    if !fit_ok && issues_broken.is_empty() {
        issues_broken.push("Fails Build Requirements".to_string());
    }

    let status = if !issues_broken.is_empty() || !fit_ok {
        "BREAKS"
    } else if !issues_fixed.is_empty() {
        "FIXES"
    } else {
        "PASS"
    };

    let safe_gain = if mode_gain_pct.is_finite() {
        mode_gain_pct
    } else {
        0.0
    };
    let raw_score = fix_bonus + (safe_gain * 0.35) - (issues_broken.len() as f64 * 50.0);
    let fix_score = (raw_score * 100.0).round() / 100.0;

    CandidateFixEvaluation {
        issues_fixed,
        issues_broken,
        status: status.to_string(),
        fix_score,
    }
}
