//! Deterministic, 100% offline PoE 2 1.0 Natural-Language Item Shopper parser and query builder.

use super::catalog::Trade2StatCatalog;
use super::matching::is_invalid_1_0_explicit_mod_for_category;
use super::query::{build_public_market_upgrade_query, build_req_filters_map_exact};
use super::{
    has_meaningful_budget, normalize_jewel_base, percent_encode, smart_min_floor_for_stat,
    ShopperParsedIntent, ShopperWantedMod, Trade2GeneratedQuery, Trade2QueryOptions,
};
use crate::pob_engine::types::PobSlotWeightsResult;
use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::{json, Map, Value};
use std::collections::HashSet;

/// Maps an equipment slot name (when no specific weapon/offhand category was parsed) to its default Trade 2 category.
pub fn slot_name_to_default_trade_category(slot: &str) -> &'static str {
    let lo = slot.trim().to_ascii_lowercase();
    match lo.as_str() {
        "helmet" => "armour.helmet",
        "body armour" => "armour.chest",
        "gloves" => "armour.gloves",
        "boots" => "armour.boots",
        "amulet" => "accessory.amulet",
        "ring 1" | "ring 2" | "ring 3" => "accessory.ring",
        "belt" => "accessory.belt",
        "flask 1" => "flask.life",
        "flask 2" => "flask.mana",
        "flask" | "charm" | "charm 1" | "charm 2" | "charm 3" | "charm 4" | "charm 5"
        | "charm 6" => "flask",
        "jewel" => "jewel",
        _ => {
            if lo.starts_with("jewel ") {
                "jewel"
            } else {
                ""
            }
        }
    }
}

fn shopper_extract_nearby_num(text: &str, m_start: usize, m_end: usize) -> Option<f64> {
    static TRAIL_NUM_RE: Lazy<Regex> =
        Lazy::new(|| Regex::new(r"(?i)^\s*(?:>=|=>|≥|>|at\s+least|min|of|\+)?\s*(\d+(?:\.\d+)?)\s*%?(?:\b|$)").unwrap());
    static LEAD_NUM_RE: Lazy<Regex> =
        Lazy::new(|| Regex::new(r"(?i)(?:^|[\s,(/])(?:\+|>=|≥|min\s*)?(\d+(?:\.\d+)?)\s*%?\s*(?:to\s+)?$").unwrap());
    static CURRENCY_CHECK_RE: Lazy<Regex> =
        Lazy::new(|| Regex::new(r"(?i)^\s*(?:ex|exalt|exalted|div|divine|chaos|lvl|lv|level)\b").unwrap());

    let before = &text[..m_start];
    let after = &text[m_end..];

    // Check leading number first (e.g. "30% cold res", "+3 minion", "25% move speed", "40% more spell damage")
    if let Some(caps) = LEAD_NUM_RE.captures(before) {
        let full_m = caps.get(0).unwrap();
        let prefix_before_num = before[..full_m.start()].trim_end();
        // Do not steal numbers that belong to "under 10", "lv 57", "ring 2", "set 1"
        let blocked_prefix = prefix_before_num.ends_with("under")
            || prefix_before_num.ends_with("below")
            || prefix_before_num.ends_with("max")
            || prefix_before_num.ends_with("lv")
            || prefix_before_num.ends_with("lvl")
            || prefix_before_num.ends_with("level")
            || prefix_before_num.ends_with("ring");
        if !blocked_prefix {
            if let Ok(v) = caps[1].parse::<f64>() {
                if v.is_finite() && v > 0.0 && v <= 5000.0 {
                    return Some(v);
                }
            }
        }
    }

    // Check number embedded at the start of the match itself (e.g. "+3 spell", "+4 proj")
    static INNER_LEAD_NUM_RE: Lazy<Regex> =
        Lazy::new(|| Regex::new(r"^\s*\+?(\d+(?:\.\d+)?)\s*%?\b").unwrap());
    if let Some(caps) = INNER_LEAD_NUM_RE.captures(&text[m_start..m_end]) {
        if let Ok(v) = caps[1].parse::<f64>() {
            if v.is_finite() && v > 0.0 && v <= 5000.0 {
                return Some(v);
            }
        }
    }

    // Check trailing number (e.g. "cold res 30", "life 100", "ms 25%")
    if let Some(caps) = TRAIL_NUM_RE.captures(after) {
        let num_end = caps.get(0).unwrap().end();
        let after_num = &after[num_end..];
        if !CURRENCY_CHECK_RE.is_match(after_num) {
            if let Ok(v) = caps[1].parse::<f64>() {
                if v.is_finite() && v > 0.0 && v <= 5000.0 {
                    return Some(v);
                }
            }
        }
    }
    None
}

/// Deterministic, 100% offline PoE 2 1.0 Natural-Language Item Shopper parser (v7.1.0).
/// Turns plain-English shopping requests like:
/// - `"instant buy chest with cold res, life and spirit under 10ex"`
/// - `"+3 minion rattling sceptre with ally damage under 5ex for friend"`
/// - `"wand with 40% more spell damage, +3 cold spell and cast speed under 50ex"`
/// - `"fix my cold and chaos res on helmet under 15ex no corrupt"`
/// into verified PoE 2 `1.0` Trade 2 filters, slot/category routing, Instant Buyout defaults,
/// and Party/Custom mode detection!
pub fn parse_shopper_prompt(
    prompt: &str,
    fallback_slot: &str,
    char_level: u32,
    div_ex: f64,
    chaos_per_div: f64,
    equipped_wep1_cat: Option<&str>,
    equipped_wep2_cat: Option<&str>,
) -> ShopperParsedIntent {
    let raw = prompt.trim();

    // 0. Explicit Unique target token: unique:"Ingenuity", name:"Morior Invictus", unique:'Headhunter', or unquoted unique:Ingenuity
    static UNIQUE_QUOTED_DQ_RE: Lazy<Regex> =
        Lazy::new(|| Regex::new(r#"(?i)\b(?:unique|name)\s*:\s*"([^"]+)""#).unwrap());
    static UNIQUE_QUOTED_SQ_RE: Lazy<Regex> =
        Lazy::new(|| Regex::new(r"(?i)\b(?:unique|name)\s*:\s*'([^']+)'").unwrap());
    static UNIQUE_UNQUOTED_RE: Lazy<Regex> =
        Lazy::new(|| Regex::new(r"(?i)\b(?:unique|name)\s*:\s*([A-Za-z0-9][A-Za-z0-9'\-]{1,48})").unwrap());

    let mut unique_name: Option<String> = None;
    let mut work_raw = raw.to_string();
    if let Some(caps) = UNIQUE_QUOTED_DQ_RE.captures(raw) {
        let nm = caps[1].trim();
        if !nm.is_empty() {
            unique_name = Some(nm.to_string());
        }
        let m = caps.get(0).unwrap();
        work_raw = format!("{} {}", &raw[..m.start()], &raw[m.end()..]);
    } else if let Some(caps) = UNIQUE_QUOTED_SQ_RE.captures(raw) {
        let nm = caps[1].trim();
        if !nm.is_empty() {
            unique_name = Some(nm.to_string());
        }
        let m = caps.get(0).unwrap();
        work_raw = format!("{} {}", &raw[..m.start()], &raw[m.end()..]);
    } else if let Some(caps) = UNIQUE_UNQUOTED_RE.captures(raw) {
        let nm = caps[1]
            .trim()
            .trim_end_matches(|c: char| matches!(c, ',' | ';' | '.'));
        if !nm.is_empty() {
            unique_name = Some(nm.to_string());
        }
        let m = caps.get(0).unwrap();
        work_raw = format!("{} {}", &raw[..m.start()], &raw[m.end()..]);
    }
    let lo = work_raw.to_ascii_lowercase();

    // 1. Instant Buyout ONLY by default ("securable"); whisper only when explicitly requested
    static ALLOW_WHISPER_RE: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r"(?i)\b(?:include\s+whispers?|allow\s+whispers?|whispers?\s+ok|in[\s-]+person|any\s+trade|with\s+whispers?)\b").unwrap()
    });
    let instant_buyout_only = !ALLOW_WHISPER_RE.is_match(&lo);

    // 2. Corrupted & Unique flags
    static NO_CORRUPT_RE: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r"(?i)\b(?:no\s+corrupt(?:ed|ion)?|uncorrupted|non[\s-]+corrupted|not\s+corrupted|craftable)\b").unwrap()
    });
    let exclude_corrupted = NO_CORRUPT_RE.is_match(&lo);

    static INCLUDE_UNIQUE_RE: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r"(?i)\b(?:uniques?|with\s+uniques?|include\s+uniques?)\b").unwrap()
    });
    let non_unique_only = unique_name.is_none() && !INCLUDE_UNIQUE_RE.is_match(&lo);

    // 3. Budget parsing (Exalted / Divine / Chaos -> Exalted Equivalent)
    static BUDGET_RE: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r"(?i)(?:(?:under|below|max|<=|<|up\s+to|budget|for)\s*)?(\d+(?:\.\d+)?)\s*(divines?|divs?|div|exalteds?|exalts?|ex|chaos)\b").unwrap()
    });
    static CHAOS_NON_CURRENCY_TAIL_RE: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r"(?i)^\s*(?:res|resist|resistance|damage|dmg|spell|skill|hit|dot|attack|to\b)").unwrap()
    });
    static BUDGET_SHORT_C_RE: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r"(?i)(?:under|below|max|<=|<|up\s+to|budget|for)\s*(\d+(?:\.\d+)?)\s*c\b").unwrap()
    });
    let eff_div_ex = if div_ex > 1.0 { div_ex } else { 300.0 };
    let eff_chaos_per_div = if chaos_per_div > 0.5 { chaos_per_div } else { 20.0 };

    let mut max_price_ex: Option<f64> = None;
    let mut max_price_currency: Option<String> = None;
    let mut max_price_native: Option<f64> = None;
    for caps in BUDGET_RE.captures_iter(&lo) {
        let unit = caps[2].to_ascii_lowercase();
        if unit.starts_with("chaos") {
            if let Some(m) = caps.get(0) {
                if CHAOS_NON_CURRENCY_TAIL_RE.is_match(&lo[m.end()..]) {
                    continue;
                }
            }
        }
        if let Ok(v) = caps[1].parse::<f64>() {
            if v.is_finite() && v > 0.0 {
                let (ex_v, canon_cur) = if unit.starts_with("div") {
                    (v * eff_div_ex, "divine")
                } else if unit.starts_with("chaos") {
                    (v * (eff_div_ex / eff_chaos_per_div), "chaos")
                } else {
                    (v, "exalted")
                };
                max_price_ex = Some((ex_v.clamp(1.0, 1_000_000.0) * 10.0).round() / 10.0);
                max_price_currency = Some(canon_cur.to_string());
                max_price_native = Some((v * 100.0).round() / 100.0);
                break;
            }
        }
    }
    if max_price_ex.is_none() {
        if let Some(caps) = BUDGET_SHORT_C_RE.captures(&lo) {
            if let Ok(v) = caps[1].parse::<f64>() {
                if v.is_finite() && v > 0.0 {
                    let ex_v = v * (eff_div_ex / eff_chaos_per_div);
                    max_price_ex = Some((ex_v.clamp(1.0, 1_000_000.0) * 10.0).round() / 10.0);
                    max_price_currency = Some("chaos".to_string());
                    max_price_native = Some((v * 100.0).round() / 100.0);
                }
            }
        }
    }

    // 4. Level cap parsing
    static LVL_EXPLICIT_RE: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r"(?i)\b(?:lv|lvl|level|req(?:uire)?s?\s*(?:lv|lvl|level)?)\s*(?:<=|<|max|under)?\s*(\d{1,3})\b").unwrap()
    });
    static LVL_PLUS_RE: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r"(?i)\+(\d)\s*(?:lv|lvl|levels?)\b").unwrap()
    });
    static LVL_PLUS_SKILL_TAIL_RE: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r"(?i)^\s*(?:(?:to|of)\s+)*(?:skills?|gems?|spells?|minions?|proj(?:ectile)?|melee|fire|cold|light(?:ning)?|chaos|phys(?:ical)?|all)\b").unwrap()
    });
    static LVL_ANY_RE: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r"(?i)\b(?:any\s+level|no\s+level\s*cap|ignore\s+level)\b").unwrap()
    });
    let plus_lvl_cap = LVL_PLUS_RE.captures_iter(&lo).find_map(|caps| {
        let m = caps.get(0)?;
        if LVL_PLUS_SKILL_TAIL_RE.is_match(&lo[m.end()..]) {
            return None;
        }
        let d = caps[1].parse::<u32>().unwrap_or(0).min(20);
        Some(char_level.saturating_add(d).clamp(1, 100))
    });
    let (max_req_level, level_explicit) = if LVL_ANY_RE.is_match(&lo) {
        (None, true)
    } else if let Some(caps) = LVL_EXPLICIT_RE.captures(&lo) {
        let l = caps[1].parse::<u32>().unwrap_or(char_level).clamp(1, 100);
        (Some(l), true)
    } else if let Some(l) = plus_lvl_cap {
        (Some(l), true)
    } else {
        (None, false)
    };

    // 5. Sort & optimization mode
    static CHEAP_RE: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r"(?i)\b(?:cheapest|cheap|budget|value|bargain|affordable|per\s*ex)\b").unwrap()
    });
    let sort_price_asc = CHEAP_RE.is_match(&lo);
    let sort_by = if sort_price_asc { Some("value".to_string()) } else { None };

    // 6. Exact PoE 2 1.0 Base Type detection (longest/specific first)
    const KNOWN_BASES: &[(&str, &str, &str, &str)] = &[
        // (base_name, slot, item_category, trade_api_category)
        ("Rattling Sceptre", "Weapon 2", "Sceptre", "weapon.sceptre"),
        ("Omen Sceptre", "Weapon 2", "Sceptre", "weapon.sceptre"),
        ("Shrine Sceptre", "Weapon 2", "Sceptre", "weapon.sceptre"),
        ("Stoic Sceptre", "Weapon 2", "Sceptre", "weapon.sceptre"),
        ("Bombard Crossbow", "Weapon 1", "Crossbow", "weapon.crossbow"),
        ("Intricate Crossbow", "Weapon 1", "Crossbow", "weapon.crossbow"),
        ("Dyad Crossbow", "Weapon 1", "Crossbow", "weapon.crossbow"),
        ("Siege Crossbow", "Weapon 1", "Crossbow", "weapon.crossbow"),
        ("Gemini Crossbow", "Weapon 1", "Crossbow", "weapon.crossbow"),
        ("Desolate Crossbow", "Weapon 1", "Crossbow", "weapon.crossbow"),
        ("Dualstring Bow", "Weapon 1", "Bow", "weapon.bow"),
        ("Gemini Bow", "Weapon 1", "Bow", "weapon.bow"),
        ("Warmonger Bow", "Weapon 1", "Bow", "weapon.bow"),
        ("Obliterator Bow", "Weapon 1", "Bow", "weapon.bow"),
        ("Zealot Bow", "Weapon 1", "Bow", "weapon.bow"),
        ("Attuned Wand", "Weapon 1", "Wand", "weapon.wand"),
        ("Siphoning Wand", "Weapon 1", "Wand", "weapon.wand"),
        ("Withered Wand", "Weapon 1", "Wand", "weapon.wand"),
        ("Volatile Wand", "Weapon 1", "Wand", "weapon.wand"),
        ("Acrid Wand", "Weapon 1", "Wand", "weapon.wand"),
        ("Bone Wand", "Weapon 1", "Wand", "weapon.wand"),
        ("Galvanic Wand", "Weapon 1", "Wand", "weapon.wand"),
        ("Chiming Staff", "Weapon 1", "Staff", "weapon.staff"),
        ("Gelid Staff", "Weapon 1", "Staff", "weapon.staff"),
        ("Voltaic Staff", "Weapon 1", "Staff", "weapon.staff"),
        ("Pyrophyte Staff", "Weapon 1", "Staff", "weapon.staff"),
        ("Reaping Staff", "Weapon 1", "Staff", "weapon.staff"),
        ("Ashen Staff", "Weapon 1", "Staff", "weapon.staff"),
        ("Prismatic Ring", "Ring 1", "Ring", "accessory.ring"),
        ("Amethyst Ring", "Ring 1", "Ring", "accessory.ring"),
        ("Sapphire Ring", "Ring 1", "Ring", "accessory.ring"),
        ("Topaz Ring", "Ring 1", "Ring", "accessory.ring"),
        ("Ruby Ring", "Ring 1", "Ring", "accessory.ring"),
        ("Gold Ring", "Ring 1", "Ring", "accessory.ring"),
        ("Breach Ring", "Ring 1", "Ring", "accessory.ring"),
        ("Unset Ring", "Ring 1", "Ring", "accessory.ring"),
        ("Solar Amulet", "Amulet", "Amulet", "accessory.amulet"),
        ("Stellar Amulet", "Amulet", "Amulet", "accessory.amulet"),
        ("Lunar Amulet", "Amulet", "Amulet", "accessory.amulet"),
        ("Amber Amulet", "Amulet", "Amulet", "accessory.amulet"),
        ("Jade Amulet", "Amulet", "Amulet", "accessory.amulet"),
        ("Lapis Amulet", "Amulet", "Amulet", "accessory.amulet"),
        ("Gold Amulet", "Amulet", "Amulet", "accessory.amulet"),
        ("Utility Belt", "Belt", "Belt", "accessory.belt"),
        ("Heavy Belt", "Belt", "Belt", "accessory.belt"),
        ("Fine Belt", "Belt", "Belt", "accessory.belt"),
        ("Linen Belt", "Belt", "Belt", "accessory.belt"),
        ("Rawhide Belt", "Belt", "Belt", "accessory.belt"),
        ("Wide Belt", "Belt", "Belt", "accessory.belt"),
        ("Double Belt", "Belt", "Belt", "accessory.belt"),
    ];

    let mut base_type: Option<String> = None;
    let mut jewel_base: Option<String> = None;
    let mut slot = if fallback_slot.trim().is_empty() {
        "Weapon 1".to_string()
    } else {
        fallback_slot.trim().to_string()
    };
    let mut slot_explicit = false;
    let mut item_category: Option<String> = None;
    let mut trade_api_category: Option<String> = None;

    for (bname, bslot, bcat, btcat) in KNOWN_BASES {
        if lo.contains(&bname.to_ascii_lowercase()) {
            base_type = Some((*bname).to_string());
            slot = (*bslot).to_string();
            slot_explicit = true;
            item_category = Some((*bcat).to_string());
            trade_api_category = Some((*btcat).to_string());
            break;
        }
    }

    // Detect explicit Jewel bases (`ruby jewel`, `emerald jewel`, `sapphire jewel`)
    if !slot_explicit {
        for (pat, jb) in [
            (r"(?i)\bruby\s+jewels?\b", "Ruby"),
            (r"(?i)\bemerald\s+jewels?\b", "Emerald"),
            (r"(?i)\bsapphire\s+jewels?\b", "Sapphire"),
        ] {
            if Regex::new(pat).unwrap().is_match(&lo) {
                jewel_base = Some(jb.to_string());
                slot = "Jewel 1".to_string();
                slot_explicit = true;
                item_category = Some("Jewel".to_string());
                trade_api_category = Some("jewel".to_string());
                break;
            }
        }
    }

    // 7. Category / Slot keyword detection (if not already matched via base type)
    if !slot_explicit {
        // Strip "energy shield" before slot keyword matching so "belt/helmet/boots with energy shield"
        // never gets hijacked by the `Shield` offhand rule!
        static ENERGY_SHIELD_SLOT_STRIP_RE: Lazy<Regex> =
            Lazy::new(|| Regex::new(r"(?i)\benergy\s+shields?\b").unwrap());
        let lo_for_slot = ENERGY_SHIELD_SLOT_STRIP_RE.replace_all(&lo, " ");
        let slot_rules: &[(&str, &str, Option<&str>, Option<&str>)] = &[
            (r"(?i)\b(?:quartersta(?:ffs?|ves)|warsta(?:ffs?|ves)|qstaffs?)\b", "Weapon 1", Some("Quarterstaff"), Some("weapon.warstaff")),
            (r"(?i)\b(?:crossbow|xbow)\b", "Weapon 1", Some("Crossbow"), Some("weapon.crossbow")),
            (r"(?i)\b(?:sceptres?|scepters?)\b", "Weapon 2", Some("Sceptre"), Some("weapon.sceptre")),
            (r"(?i)\b(?:wands?)\b", "Weapon 1", Some("Wand"), Some("weapon.wand")),
            (r"(?i)\b(?:staff|staves)\b", "Weapon 1", Some("Staff"), Some("weapon.staff")),
            (r"(?i)\b(?:focus|foci)\b", "Weapon 2", Some("Focus"), Some("armour.focus")),
            (r"(?i)\b(?:quivers?)\b", "Weapon 2", Some("Quiver"), Some("armour.quiver")),
            (r"(?i)\b(?:bucklers?)\b", "Weapon 2", Some("Buckler"), Some("armour.buckler")),
            (r"(?i)\b(?:tower\s+shields?)\b", "Weapon 2", Some("Tower Shield"), Some("armour.shield")),
            (r"(?i)\b(?:crest\s+shields?)\b", "Weapon 2", Some("Crest Shield"), Some("armour.shield")),
            (r"(?i)\b(?:targes?)\b", "Weapon 2", Some("Targe"), Some("armour.shield")),
            (r"(?i)\b(?:shields?)\b", "Weapon 2", Some("Shield"), Some("armour.shield")),
            (r"(?i)\b(?:bows?)\b", "Weapon 1", Some("Bow"), Some("weapon.bow")),
            (r"(?i)\b(?:spears?)\b", "Weapon 1", Some("Spear"), Some("weapon.spear")),
            (r"(?i)\b(?:flails?)\b", "Weapon 1", Some("Flail"), Some("weapon.flail")),
            (r"(?i)\b(?:talismans?)\b", "Weapon 1", Some("Talisman"), Some("weapon.talisman")),
            (r"(?i)\b(?:daggers?)\b", "Weapon 1", Some("Dagger"), Some("weapon.dagger")),
            (r"(?i)\b(?:claws?)\b", "Weapon 1", Some("Claw"), Some("weapon.claw")),
            (r"(?i)\b(?:traps?)\b", "Weapon 1", Some("Trap"), Some("weapon.trap")),
            (r"(?i)\b(?:two[\s-]?hand(?:ed)?\s+swords?|2h\s+swords?)\b", "Weapon 1", Some("Two Hand Sword"), Some("weapon.twosword")),
            (r"(?i)\b(?:one[\s-]?hand(?:ed)?\s+swords?|1h\s+swords?|swords?)\b", "Weapon 1", Some("One Hand Sword"), Some("weapon.onesword")),
            (r"(?i)\b(?:two[\s-]?hand(?:ed)?\s+axes?|2h\s+axes?)\b", "Weapon 1", Some("Two Hand Axe"), Some("weapon.twoaxe")),
            (r"(?i)\b(?:one[\s-]?hand(?:ed)?\s+axes?|1h\s+axes?|axes?)\b", "Weapon 1", Some("One Hand Axe"), Some("weapon.oneaxe")),
            (r"(?i)\b(?:two[\s-]?hand(?:ed)?\s+maces?|2h\s+maces?)\b", "Weapon 1", Some("Two Hand Mace"), Some("weapon.twomace")),
            (r"(?i)\b(?:one[\s-]?hand(?:ed)?\s+maces?|1h\s+maces?)\b", "Weapon 1", Some("One Hand Mace"), Some("weapon.onemace")),
            (r"(?i)\b(?:maces?)\b", "Weapon 1", Some("Two Hand Mace"), Some("weapon.twomace")),
            (r"(?i)\b(?:chestpiece|chest|body\s*armou?r|armou?r\s*chest)\b", "Body Armour", Some("Body Armour"), Some("armour.chest")),
            (r"(?i)\b(?:helmets?|helms?|headpiece)\b", "Helmet", Some("Helmet"), Some("armour.helmet")),
            (r"(?i)\b(?:gloves?|gauntlets?|mitts?)\b", "Gloves", Some("Gloves"), Some("armour.gloves")),
            (r"(?i)\b(?:boots?|greaves?|shoes?)\b", "Boots", Some("Boots"), Some("armour.boots")),
            (r"(?i)\b(?:amulets?|ammy|neck(?:lace)?)\b", "Amulet", Some("Amulet"), Some("accessory.amulet")),
            (r"(?i)\bring\s*3\b", "Ring 3", Some("Ring"), Some("accessory.ring")),
            (r"(?i)\bring\s*2\b", "Ring 2", Some("Ring"), Some("accessory.ring")),
            (r"(?i)\bring\s*1\b", "Ring 1", Some("Ring"), Some("accessory.ring")),
            (r"(?i)\b(?:rings?)\b", "Ring 1", Some("Ring"), Some("accessory.ring")),
            (r"(?i)\b(?:belts?|sash|waist)\b", "Belt", Some("Belt"), Some("accessory.belt")),
            (r"(?i)\b(?:jewels?)\b", "Jewel 1", Some("Jewel"), Some("jewel")),
            (r"(?i)\b(?:charms?)\b", "Charm 1", Some("Charm"), Some("flask")),
            (r"(?i)\b(?:life\s+flasks?)\b", "Flask 1", Some("Flask"), Some("flask.life")),
            (r"(?i)\b(?:mana\s+flasks?)\b", "Flask 2", Some("Flask"), Some("flask.mana")),
            (r"(?i)\b(?:flasks?)\b", "Flask 1", Some("Flask"), Some("flask")),
            (r"(?i)\b(?:offhand|weapon\s*2)\b", "Weapon 2", None, None),
            (r"(?i)\b(?:weapon\s*1|mainhand|weapon)\b", "Weapon 1", None, None),
        ];
        for (pat, sname, icat, tcat) in slot_rules {
            if let Ok(re) = Regex::new(pat) {
                if re.is_match(&lo_for_slot) {
                    slot = (*sname).to_string();
                    slot_explicit = true;
                    item_category = icat.map(|s| s.to_string());
                    trade_api_category = tcat.map(|s| s.to_string());
                    break;
                }
            }
        }
    }

    // Ring 2 / Ring 3 override if user wrote "sapphire ring 2"
    if slot == "Ring 1" {
        if Regex::new(r"(?i)\bring\s*3\b").unwrap().is_match(&lo) {
            slot = "Ring 3".to_string();
        } else if Regex::new(r"(?i)\bring\s*2\b").unwrap().is_match(&lo) {
            slot = "Ring 2".to_string();
        }
    }

    // Infer slot from obvious single-slot mods if user didn't name a slot (e.g. "25% move speed and fire res")
    if !slot_explicit {
        if Regex::new(r"(?i)\b(?:move(?:ment)?\s*speed|movespeed|ms)\b").unwrap().is_match(&lo)
            && !lo.contains("penalty")
        {
            slot = "Boots".to_string();
            slot_explicit = true;
            item_category = Some("Boots".to_string());
            trade_api_category = Some("armour.boots".to_string());
        } else if Regex::new(r"(?i)\b(?:ally|allies|presence)\b").unwrap().is_match(&lo) {
            slot = "Weapon 2".to_string();
            slot_explicit = true;
            item_category = Some("Sceptre".to_string());
            trade_api_category = Some("weapon.sceptre".to_string());
        } else if Regex::new(r"(?i)\b(?:additional\s+bolts?|move(?:ment)?\s*(?:speed\s*)?penalty)\b").unwrap().is_match(&lo) {
            slot = "Weapon 1".to_string();
            slot_explicit = true;
            item_category = Some("Crossbow".to_string());
            trade_api_category = Some("weapon.crossbow".to_string());
        }
    }

    // Effective trade category for slot-aware 1.0 stat disambiguation
    let eff_cat = trade_api_category
        .clone()
        .or_else(|| {
            let def = slot_name_to_default_trade_category(&slot);
            if !def.is_empty() {
                Some(def.to_string())
            } else if slot == "Weapon 1" || slot == "Weapon 1 Swap" {
                equipped_wep1_cat.filter(|s| !s.is_empty()).map(|s| s.to_string())
            } else if slot == "Weapon 2" || slot == "Weapon 2 Swap" {
                equipped_wep2_cat.filter(|s| !s.is_empty()).map(|s| s.to_string())
            } else {
                None
            }
        })
        .unwrap_or_default();

    // 8. Party / Ally / Custom Shop Mode detection
    static PARTY_EXPLICIT_RE: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r"(?i)\b(?:for\s+(?:friend|mate|buddy|ally|party|my\s+friend|my\s+mate|someone|alt)|party\s+mode|custom\s+shop)\b").unwrap()
    });
    let mut party_mode = false;
    let mut party_reason: Option<String> = None;
    if PARTY_EXPLICIT_RE.is_match(&lo) {
        party_mode = true;
        party_reason = Some("Ally / Party Shop (ranked by requested 1.0 mods & buyout value)".to_string());
    } else if slot_explicit && !eff_cat.is_empty() {
        let is_weapon_or_offhand = eff_cat.starts_with("weapon.")
            || matches!(
                eff_cat.as_str(),
                "armour.focus" | "armour.quiver" | "armour.shield" | "armour.buckler"
            );
        if is_weapon_or_offhand {
            let eq1 = equipped_wep1_cat.unwrap_or("").to_ascii_lowercase();
            let eq2 = equipped_wep2_cat.unwrap_or("").to_ascii_lowercase();
            if !eq1.is_empty() && eff_cat != eq1 && eff_cat != eq2 {
                // E.g. Crossbow character shopping for a Sceptre, Wand, Focus, or Bow!
                party_mode = true;
                let cat_label = item_category.as_deref().unwrap_or(&eff_cat);
                party_reason = Some(format!(
                    "Custom / Ally Shop ({cat_label} differs from your equipped weapon — skipping own-character PoB2 slot lock)"
                ));
            }
        }
    }

    // 9. Extract PoE 2 1.0 Wanted Mods (verified against trade2_stats.json!)
    let mut wanted_mods: Vec<ShopperWantedMod> = Vec::new();
    let mut seen_stat_ids: HashSet<String> = HashSet::new();
    let catalog = Trade2StatCatalog::global();

    #[allow(clippy::too_many_arguments)]
    fn push_mod_helper(
        wanted_mods: &mut Vec<ShopperWantedMod>,
        seen_stat_ids: &mut HashSet<String>,
        catalog: &Trade2StatCatalog,
        eff_cat: &str,
        stat_id: &str,
        label: &str,
        min: Option<f64>,
        max: Option<f64>,
        term: &str,
    ) {
        if wanted_mods.len() >= 6 {
            return;
        }
        if !catalog.valid_ids.is_empty() && !catalog.is_valid_stat_id(stat_id) {
            return;
        }
        if !eff_cat.is_empty() && is_invalid_1_0_explicit_mod_for_category(eff_cat, stat_id) {
            return;
        }
        if !seen_stat_ids.insert(stat_id.to_string()) {
            return;
        }
        wanted_mods.push(ShopperWantedMod {
            stat_id: stat_id.to_string(),
            label: label.to_string(),
            min,
            max,
            raw_term: term.to_string(),
        });
    }
    macro_rules! push_mod {
        ($sid:expr, $lbl:expr, $mn:expr, $mx:expr, $term:expr) => {
            push_mod_helper(
                &mut wanted_mods,
                &mut seen_stat_ids,
                &catalog,
                &eff_cat,
                $sid,
                $lbl,
                $mn,
                $mx,
                $term,
            )
        };
    }

    // 9a. Minion & Ally Sceptre mods (1.0 accurate — run BEFORE player resistances & cast speed to prevent cross-contamination!)
    for (pat, stat_id, lbl, term) in [
        (r"(?i)\b(?:level\s+of\s+(?:all\s+)?)?minion(?:\s+(?:skill|gem|lvl|level)s?)?\b", "explicit.stat_2162097452", "+Minion Skills", "minion skills"),
        (r"(?i)\b(?:ally|allies|presence)\s+(?:in\s+your\s+presence\s+)?(?:deal\s+)?(?:increased\s+)?(?:damage|dmg)\b", "explicit.stat_1798257884", "Allies % Damage", "ally damage"),
        (r"(?i)\b(?:ally|allies|presence)\s+(?:attack\s+speed|as)\b", "explicit.stat_1998951374", "Allies Attack Speed", "ally attack speed"),
        (r"(?i)\b(?:ally|allies|presence)\s+(?:cast\s+speed)\b", "explicit.stat_289128254", "Allies Cast Speed", "ally cast speed"),
        (r"(?i)\b(?:ally|allies|presence)\s+(?:crit(?:ical)?\s*(?:damage|dmg|bonus))\b", "explicit.stat_3057012405", "Allies Crit Bonus", "ally crit bonus"),
        (r"(?i)\b(?:ally|allies|presence)\s+(?:crit(?:ical)?(?:\s*chance)?)\b", "explicit.stat_1250712710", "Allies Crit Chance", "ally crit"),
        (r"(?i)\b(?:ally|allies|presence)\s+(?:life\s+)?regen(?:eration)?\b", "explicit.stat_4010677958", "Allies Life Regen", "ally regen"),
        (r"(?i)\b(?:ally|allies|presence)\s+(?:ele(?:mental)?\s+)?res(?:ist(?:ance)?s?)?\b", "explicit.stat_3850614073", "Allies Ele Res", "ally res"),
        (r"(?i)\bminions?\s+(?:have\s+)?(?:max(?:imum)?\s+)?life\b", "explicit.stat_770672621", "Minion Max Life", "minion life"),
    ] {
        // Avoid matching "minion life" as "+Minion Skills"
        if term == "minion skills" && Regex::new(r"(?i)\bminions?\s+(?:have\s+)?(?:max(?:imum)?\s+)?life\b").unwrap().is_match(&lo) {
            if !Regex::new(r"(?i)(?:\+\d+\s*minion|minion\s+(?:skill|gem|lvl|level)s?)").unwrap().is_match(&lo) {
                continue;
            }
        }
        if let Some(m) = Regex::new(pat).unwrap().find(&lo) {
            let num = shopper_extract_nearby_num(&lo, m.start(), m.end());
            push_mod!(stat_id, lbl, num, None, term);
        }
    }

    // 9b. Compound resistances like "cold and chaos res", "fire, cold and lightning res"
    static COMPOUND_RES_RE: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r"(?i)\b((?:fire|cold|lightning|light|chaos)(?:\s*(?:,|/|&|\band\b)\s*(?:fire|cold|lightning|light|chaos))+)\s+(?:res|resist|resists|resistance|resistances)\b").unwrap()
    });
    for caps in COMPOUND_RES_RE.captures_iter(&lo) {
        let m = caps.get(0).unwrap();
        let num = shopper_extract_nearby_num(&lo, m.start(), m.end());
        let list_part = &caps[1];
        if list_part.contains("cold") {
            push_mod!("explicit.stat_4220027924", "Cold Res", num, None, "cold res");
        }
        if list_part.contains("fire") {
            push_mod!("explicit.stat_3372524247", "Fire Res", num, None, "fire res");
        }
        if list_part.contains("light") {
            push_mod!("explicit.stat_1671376347", "Lightning Res", num, None, "lightning res");
        }
        if list_part.contains("chaos") {
            push_mod!("explicit.stat_2923486259", "Chaos Res", num, None, "chaos res");
        }
    }

    // 9c. Individual resistances & total elemental res
    for (pat, stat_id, lbl, term) in [
        (r"(?i)\bcold\s+(?:res|resist|resistance)\b", "explicit.stat_4220027924", "Cold Res", "cold res"),
        (r"(?i)\bfire\s+(?:res|resist|resistance)\b", "explicit.stat_3372524247", "Fire Res", "fire res"),
        (r"(?i)\b(?:lightning|light)\s+(?:res|resist|resistance)\b", "explicit.stat_1671376347", "Lightning Res", "lightning res"),
        (r"(?i)\bchaos\s+(?:res|resist|resistance)\b", "explicit.stat_2923486259", "Chaos Res", "chaos res"),
    ] {
        if let Some(m) = Regex::new(pat).unwrap().find(&lo) {
            let num = shopper_extract_nearby_num(&lo, m.start(), m.end());
            push_mod!(stat_id, lbl, num, None, term);
        }
    }
    let has_ally_res = seen_stat_ids.contains("explicit.stat_3850614073");
    let has_specific_res = seen_stat_ids.contains("explicit.stat_4220027924")
        || seen_stat_ids.contains("explicit.stat_3372524247")
        || seen_stat_ids.contains("explicit.stat_1671376347")
        || seen_stat_ids.contains("explicit.stat_2923486259");
    if !has_ally_res {
        if let Some(m) = Regex::new(r"(?i)\b(?:all\s+(?:ele(?:mental)?\s+)?res(?:ist(?:ance)?s?)?|ele(?:mental)?\s+res(?:ist(?:ance)?s?)?|total\s+res(?:ist(?:ance)?s?)?)\b").unwrap().find(&lo) {
            let num = shopper_extract_nearby_num(&lo, m.start(), m.end());
            push_mod!("pseudo.pseudo_total_elemental_resistance", "Total Ele Res", num, None, "ele res");
        } else if !has_specific_res {
            if let Some(m) = Regex::new(r"(?i)\b(?:resistances|resists)\b").unwrap().find(&lo) {
                let num = shopper_extract_nearby_num(&lo, m.start(), m.end());
                push_mod!("pseudo.pseudo_total_elemental_resistance", "Total Ele Res", num, None, "ele res");
            }
        }
    }

    // 9d. Caster mods — strictly 1.0 slot-disambiguated `#% more Spell Damage` (Wand/Staff/Focus)!
    if let Some(m) = Regex::new(r"(?i)\b(?:more\s+spell\s+(?:damage|dmg)|spell\s+(?:damage|dmg))\b").unwrap().find(&lo) {
        let num = shopper_extract_nearby_num(&lo, m.start(), m.end());
        match eff_cat.as_str() {
            "weapon.wand" => push_mod!("explicit.stat_586295982", "% More Spell Dmg (Wand)", num, None, "more spell damage"),
            "weapon.staff" => push_mod!("explicit.stat_2886964002", "% More Spell Dmg (Staff)", num, None, "more spell damage"),
            "armour.focus" => push_mod!("explicit.stat_3217704906", "% More Spell Dmg (Focus)", num, None, "more spell damage"),
            _ => push_mod!("explicit.stat_2974417149", "% Spell Damage", num, None, "spell damage"),
        }
    }

    for (pat, stat_id, lbl, term) in [
        (r"(?i)\bcold\s+spell(?:\s+(?:skill|gem|lvl|level)s?)?\b", "explicit.stat_2254480358", "+Cold Spell Skills", "cold spell"),
        (r"(?i)\bfire\s+spell(?:\s+(?:skill|gem|lvl|level)s?)?\b", "explicit.stat_591105508", "+Fire Spell Skills", "fire spell"),
        (r"(?i)\b(?:lightning|light)\s+spell(?:\s+(?:skill|gem|lvl|level)s?)?\b", "explicit.stat_1545858329", "+Lightning Spell Skills", "lightning spell"),
        (r"(?i)\bchaos\s+spell(?:\s+(?:skill|gem|lvl|level)s?)?\b", "explicit.stat_4226189338", "+Chaos Spell Skills", "chaos spell"),
        (r"(?i)\b(?:phys|physical)\s+spell(?:\s+(?:skill|gem|lvl|level)s?)?\b", "explicit.stat_1600707273", "+Physical Spell Skills", "phys spell"),
        (r"(?i)\b(?:all\s+)?spell\s+(?:skill|gem|lvl|level)s?\b|\+\d+\s+spell\b", "explicit.stat_124131830", "+All Spell Skills", "all spell"),
        (r"(?i)\bcast\s+speed\b", "explicit.stat_2891184298", "Cast Speed", "cast speed"),
        (r"(?i)\bextra\s+cold(?:\s+damage)?\b", "explicit.stat_2505884597", "Gain Extra Cold", "extra cold"),
        (r"(?i)\bextra\s+fire(?:\s+damage)?\b", "explicit.stat_3015669065", "Gain Extra Fire", "extra fire"),
        (r"(?i)\bextra\s+(?:lightning|light)(?:\s+damage)?\b", "explicit.stat_3278136794", "Gain Extra Lightning", "extra lightning"),
        (r"(?i)\bspell\s+crit(?:ical)?\s*(?:damage|dmg|bonus)\b", "explicit.stat_274716455", "Spell Crit Bonus", "spell crit bonus"),
        (r"(?i)\bspell\s+crit(?:ical)?(?:\s*chance)?\b", "explicit.stat_737908626", "Spell Crit Chance", "spell crit"),
    ] {
        if let Some(m) = Regex::new(pat).unwrap().find(&lo) {
            // Do not double-match "+3 cold spell" as "+All Spell Skills"
            if term == "all spell"
                && (seen_stat_ids.contains("explicit.stat_2254480358")
                    || seen_stat_ids.contains("explicit.stat_591105508")
                    || seen_stat_ids.contains("explicit.stat_1545858329")
                    || seen_stat_ids.contains("explicit.stat_4226189338")
                    || seen_stat_ids.contains("explicit.stat_1600707273"))
            {
                continue;
            }
            // Skip player Cast Speed if already captured as "ally cast speed"
            if term == "cast speed" && seen_stat_ids.contains("explicit.stat_289128254") {
                continue;
            }
            let num = shopper_extract_nearby_num(&lo, m.start(), m.end());
            push_mod!(stat_id, lbl, num, None, term);
        }
    }

    // 9e. Crossbow / Bow / Attack mods
    let is_martial_weapon = eff_cat.starts_with("weapon.")
        && !matches!(eff_cat.as_str(), "weapon.wand" | "weapon.staff" | "weapon.sceptre");

    if let Some(m) = Regex::new(r"(?i)\b(?:reduced\s+)?move(?:ment)?\s*(?:speed\s*)?penalty\b").unwrap().find(&lo) {
        let num = shopper_extract_nearby_num(&lo, m.start(), m.end());
        // Trade 2 stores `#% increased Movement Speed Penalty` -> reduced is negative (`max: -X`)!
        let max_v = Some(-(num.unwrap_or(1.0).abs()));
        push_mod!("explicit.stat_2590797182", "Reduced Move Penalty", None, max_v, "move penalty");
    }
    if let Some(m) = Regex::new(r"(?i)\bproj(?:ectile)?(?:\s*(?:skill|gem|lvl|level)s?)?\b").unwrap().find(&lo) {
        let num = shopper_extract_nearby_num(&lo, m.start(), m.end());
        push_mod!("explicit.stat_1202301673", "+Projectile Skills", num, None, "projectile skills");
    }
    if let Some(m) = Regex::new(r"(?i)\b(?:additional\s+bolts?|extra\s+bolts?|loads?\s+(?:an\s+)?additional\s+bolt)\b").unwrap().find(&lo) {
        let num = shopper_extract_nearby_num(&lo, m.start(), m.end());
        push_mod!("explicit.stat_1967051901", "Additional Bolt", num, None, "additional bolt");
    }
    if let Some(m) = Regex::new(r"(?i)\battack\s+speed\b").unwrap().find(&lo) {
        // Skip if already captured as "ally attack speed"
        if !seen_stat_ids.contains("explicit.stat_1998951374") {
            let num = shopper_extract_nearby_num(&lo, m.start(), m.end());
            let sid = if is_martial_weapon { "explicit.stat_210067635" } else { "explicit.stat_681332047" };
            push_mod!(sid, "Attack Speed", num, None, "attack speed");
        }
    }
    if let Some(m) = Regex::new(r"(?i)\b(?:flat|added)\s+(?:lightning|light)(?:\s+damage)?\b").unwrap().find(&lo) {
        let num = shopper_extract_nearby_num(&lo, m.start(), m.end());
        let sid = if is_martial_weapon { "explicit.stat_3336890334" } else { "explicit.stat_1754445556" };
        push_mod!(sid, "Flat Lightning Dmg", num, None, "flat lightning");
    }
    if let Some(m) = Regex::new(r"(?i)\b(?:flat|added)\s+cold(?:\s+damage)?\b").unwrap().find(&lo) {
        let num = shopper_extract_nearby_num(&lo, m.start(), m.end());
        let sid = if is_martial_weapon { "explicit.stat_1037193709" } else { "explicit.stat_4067062424" };
        push_mod!(sid, "Flat Cold Dmg", num, None, "flat cold");
    }
    if let Some(m) = Regex::new(r"(?i)\b(?:flat|added)\s+fire(?:\s+damage)?\b").unwrap().find(&lo) {
        let num = shopper_extract_nearby_num(&lo, m.start(), m.end());
        let sid = if is_martial_weapon { "explicit.stat_709508406" } else { "explicit.stat_1573130764" };
        push_mod!(sid, "Flat Fire Dmg", num, None, "flat fire");
    }
    if let Some(m) = Regex::new(r"(?i)\b(?:flat|added)\s+(?:phys|physical)(?:\s+damage)?\b").unwrap().find(&lo) {
        let num = shopper_extract_nearby_num(&lo, m.start(), m.end());
        let sid = if is_martial_weapon { "explicit.stat_1940865751" } else { "explicit.stat_3032590688" };
        push_mod!(sid, "Flat Physical Dmg", num, None, "flat phys");
    } else if is_martial_weapon {
        if let Some(m) = Regex::new(r"(?i)\b(?:%\s*)?(?:phys|physical)(?:\s+damage|\s+dmg)?\b").unwrap().find(&lo) {
            let num = shopper_extract_nearby_num(&lo, m.start(), m.end());
            push_mod!("explicit.stat_1509134228", "% Physical Damage", num, None, "phys damage");
        }
    }
    if !seen_stat_ids.contains("explicit.stat_274716455") && !seen_stat_ids.contains("explicit.stat_3057012405") {
        if let Some(m) = Regex::new(r"(?i)\bcrit(?:ical)?\s*(?:damage|dmg|bonus|multi)\b").unwrap().find(&lo) {
            let num = shopper_extract_nearby_num(&lo, m.start(), m.end());
            let sid = if is_martial_weapon { "explicit.stat_2694482655" } else { "explicit.stat_3556824919" };
            push_mod!(sid, "Crit Damage Bonus", num, None, "crit bonus");
        }
    }
    if !seen_stat_ids.contains("explicit.stat_737908626")
        && !seen_stat_ids.contains("explicit.stat_1250712710")
        && !seen_stat_ids.contains("explicit.stat_2694482655")
        && !seen_stat_ids.contains("explicit.stat_3556824919")
    {
        if let Some(m) = Regex::new(r"(?i)\bcrit(?:ical)?(?:\s+(?:hit\s+)?chance)?\b").unwrap().find(&lo) {
            let num = shopper_extract_nearby_num(&lo, m.start(), m.end());
            let sid = if is_martial_weapon { "explicit.stat_2375316951" } else { "explicit.stat_587431675" };
            push_mod!(sid, "Crit Chance", num, None, "crit");
        }
    }

    // 9f. Defences, Movement Speed, Spirit, Mana, Attributes, Rarity
    if !seen_stat_ids.contains("explicit.stat_2590797182") {
        if let Some(m) = Regex::new(r"(?i)\b(?:move(?:ment)?\s*speed|movespeed|ms)\b").unwrap().find(&lo) {
            let num = shopper_extract_nearby_num(&lo, m.start(), m.end());
            push_mod!("explicit.stat_2250533757", "Move Speed", num, None, "move speed");
        }
    }
    let mut min_spirit: Option<f64> = None;
    if let Some(m) = Regex::new(r"(?i)\bspirit\b").unwrap().find(&lo) {
        let num = shopper_extract_nearby_num(&lo, m.start(), m.end());
        let has_pct = lo[..m.start()].chars().rev().take(14).any(|c| c == '%')
            || lo[m.end()..].chars().take(14).any(|c| c == '%');
        if eff_cat == "weapon.sceptre" {
            if let Some(v) = num.filter(|&n| !has_pct && n >= 100.0) {
                min_spirit = Some(v);
            } else {
                push_mod!("explicit.stat_3984865854", "% Spirit (Sceptre)", num, None, "spirit");
            }
        } else {
            push_mod!("explicit.stat_3981240776", "+Spirit", num, None, "spirit");
        }
    }
    if !eff_cat.starts_with("flask") {
        if let Some(m) = Regex::new(r"(?i)\b(?:max(?:imum)?\s+)?(?:life|hp)\b").unwrap().find(&lo) {
            let prefix = &lo[..m.start()];
            let is_minion_or_regen = prefix.trim_end().ends_with("minion")
                || prefix.trim_end().ends_with("minions")
                || lo[m.end()..].trim_start().starts_with("regen");
            if !is_minion_or_regen {
                let num = shopper_extract_nearby_num(&lo, m.start(), m.end());
                push_mod!("explicit.stat_3299347043", "+Max Life", num, None, "life");
            }
        }
    }
    if eff_cat != "accessory.ring" {
        if let Some(m) = Regex::new(r"(?i)\b(?:energy\s+shield|\bes\b)\b").unwrap().find(&lo) {
            let num = shopper_extract_nearby_num(&lo, m.start(), m.end());
            let sid = if eff_cat == "accessory.amulet" || eff_cat == "accessory.belt" {
                "explicit.stat_3489782002"
            } else if eff_cat == "jewel" {
                "explicit.stat_2482852589"
            } else {
                "explicit.stat_4052037485"
            };
            push_mod!(sid, "Energy Shield", num, None, "energy shield");
        }
    }
    if let Some(m) = Regex::new(r"(?i)\b(?:runic\s+ward|ward)\b").unwrap().find(&lo) {
        let num = shopper_extract_nearby_num(&lo, m.start(), m.end());
        let sid = if non_unique_only
            || eff_cat == "accessory.amulet"
            || eff_cat.starts_with("weapon.")
        {
            "explicit.stat_3336230913"
        } else {
            "explicit.stat_774059442"
        };
        push_mod!(sid, "Runic Ward", num, None, "runic ward");
    }
    if let Some(m) = Regex::new(r"(?i)\bblock(?:\s+chance)?\b").unwrap().find(&lo) {
        let num = shopper_extract_nearby_num(&lo, m.start(), m.end());
        let sid = if eff_cat == "armour.shield" || eff_cat == "armour.buckler" {
            "explicit.stat_2481353198"
        } else {
            "explicit.stat_4147897060"
        };
        push_mod!(sid, "% Block Chance", num, None, "block");
    }
    if let Some(m) = Regex::new(r"(?i)\b(?:mana\s+leech|leech\s+mana)\b").unwrap().find(&lo) {
        let num = shopper_extract_nearby_num(&lo, m.start(), m.end());
        let sid = if eff_cat.starts_with("weapon.") {
            "explicit.stat_669069897"
        } else {
            "explicit.stat_707457662"
        };
        push_mod!(sid, "Mana Leech", num, None, "mana leech");
    }
    if let Some(m) = Regex::new(r"(?i)\bmana\s+regen(?:eration)?\b").unwrap().find(&lo) {
        let num = shopper_extract_nearby_num(&lo, m.start(), m.end());
        push_mod!("explicit.stat_789117908", "Mana Regen", num, None, "mana regen");
    } else if !eff_cat.starts_with("flask")
        && !seen_stat_ids.contains("explicit.stat_669069897")
        && !seen_stat_ids.contains("explicit.stat_707457662")
    {
        if let Some(m) = Regex::new(r"(?i)\b(?:max(?:imum)?\s+)?mana\b").unwrap().find(&lo) {
            let num = shopper_extract_nearby_num(&lo, m.start(), m.end());
            push_mod!("explicit.stat_1050105434", "+Max Mana", num, None, "mana");
        }
    }
    if let Some(m) = Regex::new(r"(?i)\b(?:item\s+rarity|rarity|\bmf\b)\b").unwrap().find(&lo) {
        let num = shopper_extract_nearby_num(&lo, m.start(), m.end());
        push_mod!("explicit.stat_3917489142", "Item Rarity", num, None, "rarity");
    }
    if let Some(m) = Regex::new(r"(?i)\b(?:all\s+attr(?:ibute)?s?|all\s+stats)\b").unwrap().find(&lo) {
        let num = shopper_extract_nearby_num(&lo, m.start(), m.end());
        push_mod!("explicit.stat_1379411836", "+All Attributes", num, None, "all attributes");
    } else {
        for (pat, sid, lbl, term) in [
            (r"(?i)\b(?:strength|str)\b", "explicit.stat_4080418644", "+Strength", "str"),
            (r"(?i)\b(?:dexterity|dex)\b", "explicit.stat_3261801346", "+Dexterity", "dex"),
            (r"(?i)\b(?:intelligence|int)\b", "explicit.stat_328541901", "+Intelligence", "int"),
        ] {
            if let Some(m) = Regex::new(pat).unwrap().find(&lo) {
                let num = shopper_extract_nearby_num(&lo, m.start(), m.end());
                push_mod!(sid, lbl, num, None, term);
            }
        }
    }

    // 10. Mode inference from prompt wording
    let wants_dps = Regex::new(r"(?i)\b(?:dps|damage|dmg|offen[cs]e|boss|clear|crit|spell|attack\s+speed|cast\s+speed|proj)\b").unwrap().is_match(&lo);
    let wants_surv = Regex::new(r"(?i)\b(?:survival|tank|ehp|defen[cs]e|fix\s+(?:my\s+)?.*res|cap\s+.*res|cold\s+res|fire\s+res|light(?:ning)?\s+res|chaos\s+res|ele\s+res|resist)\b").unwrap().is_match(&lo);
    let mode = match (wants_dps, wants_surv) {
        (true, false) => Some("dps".to_string()),
        (false, true) => Some("survival".to_string()),
        _ => None,
    };

    // 11. Human-readable Filter Pills summarizing exactly how Omen understood the prompt
    let mut filter_pills: Vec<String> = Vec::new();
    filter_pills.push(if instant_buyout_only {
        "Instant Buyout Only".to_string()
    } else {
        "Instant + Whisper".to_string()
    });
    if party_mode {
        filter_pills.push("Ally / Custom Shop".to_string());
    }
    if let Some(ref uname) = unique_name {
        filter_pills.push(format!("Unique: {}", uname));
    } else if let Some(ref bt) = base_type {
        filter_pills.push(bt.clone());
    } else if let Some(ref jb) = jewel_base {
        filter_pills.push(format!("{jb} Jewel"));
    } else if let Some(ref ic) = item_category {
        filter_pills.push(ic.clone());
    } else {
        filter_pills.push(slot.clone());
    }
    if let Some(lvl) = max_req_level {
        filter_pills.push(format!("<= Lv {lvl}"));
    }
    if let (Some(cur), Some(nat)) = (max_price_currency.as_deref(), max_price_native) {
        let lbl = match cur {
            "divine" => {
                if (nat - nat.round()).abs() < 0.05 {
                    format!("<= {:.0} Div", nat.round())
                } else {
                    format!("<= {:.1} Div", nat)
                }
            }
            "chaos" => format!("<= {:.0} Chaos", nat.round()),
            _ => format!("<= {:.0} Ex", nat.round()),
        };
        filter_pills.push(lbl);
    } else if let Some(px) = max_price_ex {
        filter_pills.push(format!("<= {:.0} Ex", px));
    }
    if exclude_corrupted {
        filter_pills.push("Uncorrupted".to_string());
    }
    if unique_name.is_none() && !non_unique_only {
        filter_pills.push("+Uniques".to_string());
    }
    if let Some(sp) = min_spirit {
        filter_pills.push(format!("Spirit >= {:.0}", sp));
    }
    for wm in &wanted_mods {
        if let Some(v) = wm.min {
            filter_pills.push(format!("{} >= {:.0}", wm.label, v));
        } else if let Some(v) = wm.max {
            filter_pills.push(format!("{} <= {:.0}", wm.label, v));
        } else {
            filter_pills.push(wm.label.clone());
        }
    }

    ShopperParsedIntent {
        prompt: raw.to_string(),
        slot,
        slot_explicit,
        item_category,
        trade_api_category: if eff_cat.is_empty() { None } else { Some(eff_cat) },
        base_type,
        jewel_base,
        unique_name,
        min_spirit,
        mode,
        max_price_ex,
        max_price_currency,
        max_price_native,
        max_req_level,
        req_str_max: None,
        req_dex_max: None,
        req_int_max: None,
        level_explicit,
        instant_buyout_only,
        exclude_corrupted,
        non_unique_only,
        sort_by,
        sort_price_asc,
        party_mode,
        party_reason,
        wanted_mods,
        filter_pills,
    }
}

/// Builds a 100% GGG ToS-safe public Trade 2 query for Omen's Smart Item Shopper (v8.7.0).
/// Supports Instant Buyout Only (`securable` default), exact `base_type` / `jewel_base`,
/// full `req_filters.{lvl,str,dex,int}`, native currency filtering, smart minimum floors for
/// budgeted un-numbered mods, explicit `wanted_mods`, or PoB2 slot-weight fallback!
pub fn build_shopper_trade2_query(
    trade_api_category: &str,
    wanted_mods: &[ShopperWantedMod],
    fallback_weights: Option<&PobSlotWeightsResult>,
    league: &str,
    opts: &Trade2QueryOptions,
) -> Trade2GeneratedQuery {
    let unique_name = opts
        .unique_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let mut min_spirit = opts.min_spirit.filter(|v| v.is_finite() && *v > 0.0);
    for wm in wanted_mods {
        if wm.stat_id.trim().eq_ignore_ascii_case("equipment.spirit") {
            if let Some(sp) = wm.min.filter(|v| v.is_finite() && *v > 0.0) {
                min_spirit = Some(min_spirit.map(|cur| cur.max(sp)).unwrap_or(sp));
            }
        }
    }

    if unique_name.is_none() && min_spirit.is_none() && wanted_mods.is_empty() {
        if let Some(w) = fallback_weights {
            return build_public_market_upgrade_query(w, league, opts);
        }
    }

    let catalog = Trade2StatCatalog::global();
    let status_opt = opts.status.as_deref().unwrap_or("securable");
    let jewel_base = normalize_jewel_base(opts.jewel_base.as_deref());
    let eff_cat = if !trade_api_category.is_empty() {
        trade_api_category
    } else if jewel_base.is_some() {
        "jewel"
    } else {
        ""
    };
    let meaningful_budget = has_meaningful_budget(opts);

    let mut filters = Map::new();
    let mut tf = Map::new();
    if unique_name.is_some() {
        tf.insert("rarity".to_string(), json!({ "option": "unique" }));
    } else {
        if !eff_cat.is_empty() {
            tf.insert("category".to_string(), json!({ "option": eff_cat }));
        }
        if opts.non_unique_only {
            tf.insert("rarity".to_string(), json!({ "option": "nonunique" }));
        }
    }
    if !tf.is_empty() {
        filters.insert("type_filters".to_string(), json!({ "filters": tf }));
    }

    let mut eq_filter_count = 0usize;
    if let Some(sp) = min_spirit {
        eq_filter_count += 1;
        filters.insert(
            "equipment_filters".to_string(),
            json!({
                "disabled": false,
                "filters": { "spirit": { "min": sp } }
            }),
        );
    }

    let rf = build_req_filters_map_exact(opts);
    if !rf.is_empty() {
        filters.insert(
            "req_filters".to_string(),
            json!({ "disabled": false, "filters": Value::Object(rf) }),
        );
    }

    if let Some(max_p) = opts.max_price.filter(|&p| p > 0) {
        let price_obj = match opts.max_price_currency.as_deref().filter(|s| !s.is_empty()) {
            Some(cur) => json!({ "option": cur, "max": max_p }),
            None => json!({ "max": max_p }),
        };
        filters.insert(
            "trade_filters".to_string(),
            json!({ "filters": { "price": price_obj } }),
        );
    }

    if opts.exclude_corrupted {
        filters.insert(
            "misc_filters".to_string(),
            json!({ "disabled": false, "filters": { "corrupted": { "option": "false" } } }),
        );
    }

    let mut and_filters: Vec<Value> = Vec::new();
    let mut seen_ids: HashSet<String> = HashSet::new();
    for wm in wanted_mods {
        if and_filters.len() >= 6 {
            break;
        }
        if wm.stat_id.trim().eq_ignore_ascii_case("equipment.spirit") {
            continue;
        }
        if !catalog.valid_ids.is_empty() && !catalog.is_valid_stat_id(&wm.stat_id) {
            continue;
        }
        if unique_name.is_none()
            && !eff_cat.is_empty()
            && is_invalid_1_0_explicit_mod_for_category(eff_cat, &wm.stat_id)
        {
            continue;
        }
        if !seen_ids.insert(wm.stat_id.clone()) {
            continue;
        }
        let mut f_obj = Map::new();
        f_obj.insert("id".to_string(), json!(wm.stat_id));
        let mut val_obj = Map::new();
        // Bug 2 fix: when wanted_mods has un-numbered mods and budget >= 20 Ex / >= 1 Div,
        // apply smart level-aware minimum floors so `price: asc` skips 1 Ex trash!
        let eff_min = wm.min.filter(|v| v.is_finite()).or_else(|| {
            if wm.max.is_none() && unique_name.is_none() && meaningful_budget {
                smart_min_floor_for_stat(&wm.stat_id, opts.max_level, eff_cat)
            } else {
                None
            }
        });
        if let Some(mn) = eff_min {
            val_obj.insert("min".to_string(), json!(mn));
        }
        if let Some(mx) = wm.max.filter(|v| v.is_finite()) {
            val_obj.insert("max".to_string(), json!(mx));
        }
        if !val_obj.is_empty() {
            f_obj.insert("value".to_string(), Value::Object(val_obj));
        }
        and_filters.push(Value::Object(f_obj));
    }

    let stats_arr = vec![json!({
        "type": "and",
        "filters": and_filters
    })];

    let cat_lo = eff_cat.to_ascii_lowercase();
    let is_attack_weapon = unique_name.is_none()
        && cat_lo.starts_with("weapon.")
        && !matches!(
            cat_lo.as_str(),
            "weapon.wand" | "weapon.sceptre" | "weapon.staff" | "weapon.rod"
        );
    let sort_obj = if unique_name.is_some() || opts.sort_price_asc {
        json!({ "price": "asc" })
    } else if is_attack_weapon {
        json!({ "dps": "desc" })
    } else {
        json!({ "price": "asc" })
    };

    let mut query_inner = Map::new();
    query_inner.insert("status".to_string(), json!({ "option": status_opt }));
    if let Some(uname) = unique_name {
        query_inner.insert("name".to_string(), json!(uname));
    }
    if let Some(bt) = opts.base_type.as_deref().map(|s| s.trim()).filter(|s| !s.is_empty()) {
        query_inner.insert("type".to_string(), json!(bt));
    } else if unique_name.is_none() {
        if let Some(jb) = jewel_base.filter(|_| cat_lo == "jewel") {
            query_inner.insert("type".to_string(), json!(jb));
        }
    }
    query_inner.insert("filters".to_string(), Value::Object(filters));
    query_inner.insert("stats".to_string(), Value::Array(stats_arr));

    let query_json = json!({
        "query": Value::Object(query_inner),
        "sort": sort_obj
    });

    let encoded_league = percent_encode(league);
    let encoded_q = percent_encode(&query_json.to_string());
    let url = format!(
        "https://www.pathofexile.com/trade2/search/poe2/{}?q={}",
        encoded_league, encoded_q
    );

    Trade2GeneratedQuery {
        url,
        query_json,
        filter_count: and_filters.len() + eq_filter_count,
        complexity_used: 8 + and_filters.len() * 4 + eq_filter_count * 3,
        trade_api_category: eff_cat.to_string(),
    }
}
