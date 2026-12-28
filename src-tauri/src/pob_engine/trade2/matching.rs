//! Exiled Exchange 2-style PoE 2 mod matcher, equipment filter defaults, and synthetic pseudo stats.

use super::catalog::{strip_qualifiers, Trade2StatCatalog};
use super::{
    item_type_to_trade_category, Trade2EquipmentFilterDefault, Trade2MatchedMod,
    ATTACHED_RANGE_RE, NUM_RE, SLOT_SPECIFIC_STAT_HASHES,
};
use crate::pob_engine::types::PobParsedItemInfo;
use once_cell::sync::Lazy;
use regex::Regex;
use std::collections::HashMap;

static RANGE_TO_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)([+-]?\d+(?:\.\d+)?)\s+to\s+([+-]?\d+(?:\.\d+)?)").unwrap());

pub(super) fn should_prefer_local(parsed: &PobParsedItemInfo, mod_line: &str) -> bool {
    let lo = mod_line.to_ascii_lowercase();
    if parsed.weapon.is_some() || parsed.item_type.eq_ignore_ascii_case("Sceptre") {
        if parsed.item_type.eq_ignore_ascii_case("Sceptre") && lo.contains("spirit") {
            return true;
        }
        // Martial weapons use local Attack Speed, Accuracy, Crit Chance, Phys%/Flat
        // (NEVER force local on leech mods like "Leeches #% of Physical Damage as Mana/Life"!)
        if parsed.weapon.is_some() {
            if lo.contains("leech") {
                return false;
            }
            return lo.contains("physical damage")
                || lo.contains("adds ")
                || lo.contains("attack speed")
                || lo.contains("critical hit chance")
                || lo.contains("accuracy rating");
        }
    }
    if parsed.armour.is_some() {
        // Energy Shield Recharge, Leech, and Armour Break are global, never local!
        if lo.contains("recharge") || lo.contains("leech") || lo.contains("armour break") {
            return false;
        }
        // Local Block Chance applies ONLY to Shields & Bucklers (never Body/Boots/Helmet/Gloves/Focus/Amulet!)
        if lo.contains("block chance") {
            return parsed.item_type.eq_ignore_ascii_case("Shield")
                || parsed.item_type.eq_ignore_ascii_case("Tower Shield")
                || parsed.item_type.eq_ignore_ascii_case("Crest Shield")
                || parsed.item_type.eq_ignore_ascii_case("Targe")
                || parsed.item_type.eq_ignore_ascii_case("Buckler");
        }
        if lo.contains("runic ward") {
            // Rare Verisium/Alloy explicit Runic Ward uses global explicit.stat_3336230913;
            // explicit.stat_774059442 is Unique-only (rune lookups use group="rune" -> rune.stat_774059442).
            return parsed.rarity.eq_ignore_ascii_case("UNIQUE")
                || parsed.rarity.eq_ignore_ascii_case("RELIC");
        }
        return lo.contains("armour")
            || lo.contains("evasion")
            || lo.contains("energy shield");
    }
    false
}

fn item_qualifier_hint(parsed: &PobParsedItemInfo) -> Option<&'static str> {
    match parsed.item_type.as_str() {
        "Jewel" => Some("jewel"),
        "Flask" => Some("flask"),
        "Charm" => Some("charm"),
        _ => None,
    }
}

fn is_high_value_default_mod(mod_line: &str, category: &str, value: Option<f64>) -> bool {
    if category.eq_ignore_ascii_case("rune") {
        return false;
    }
    if category.eq_ignore_ascii_case("enchant") {
        // Amulet anoint enchant ("Allocates <Notable>") is high-value and searchable!
        return mod_line
            .trim_start()
            .to_ascii_lowercase()
            .starts_with("allocates ");
    }
    let lo = mod_line.to_ascii_lowercase();
    if lo.contains("light radius")
        || lo.contains("stun duration")
        || lo.contains("thorns")
        || lo.contains("attribute requirements")
        || lo.contains("life regeneration")
        || lo.contains("armour break")
    {
        return false;
    }
    // Exclude low-value Allies in your Presence accuracy/regen/stun junk
    if lo.contains("allies in your presence")
        && (lo.contains("accuracy")
            || lo.contains("regenerate")
            || lo.contains("regen")
            || lo.contains("light radius")
            || lo.contains("stun"))
    {
        return false;
    }
    // Exclude low-roll trash thresholds
    if lo.contains("to maximum life") && !lo.contains('%') {
        return value.map(|v| v >= 35.0).unwrap_or(true);
    }
    if (lo.contains("to fire resistance")
        || lo.contains("to cold resistance")
        || lo.contains("to lightning resistance"))
        && !lo.contains(" and ")
        && !lo.contains("all elemental")
    {
        return value.map(|v| v >= 20.0).unwrap_or(true);
    }
    if lo.contains("to chaos resistance") && !lo.contains(" and ") {
        return value.map(|v| v >= 12.0).unwrap_or(true);
    }
    if lo.contains('%')
        && (lo.contains("evasion") || lo.contains("armour") || lo.contains("energy shield"))
        && !lo.contains("recharge")
        && !lo.contains("damage")
    {
        return value.map(|v| v >= 25.0).unwrap_or(true);
    }
    if lo.contains("leech") {
        if lo.contains("increased amount of") {
            return value.map(|v| v >= 20.0).unwrap_or(false);
        }
        return value.map(|v| v >= 4.0).unwrap_or(false);
    }

    // High-value PoE 2 1.0 mods
    if lo.contains("level of")
        || lo.contains("movement speed")
        || lo.contains("charm slot")
        || lo.contains("additional arrow")
        || lo.contains("additional projectile")
        || lo.contains("additional bolt")
        || lo.contains("cooldown use")
        || lo.contains("additional curse")
        || lo.contains("maximum summoned")
        || lo.contains("more spell")
        || lo.contains("as extra ")
        || lo.contains("adds ")
        || lo.contains("critical")
        || lo.contains("deflect")
        || lo.contains("runic ward")
    {
        return true;
    }
    if lo.contains("rarity of items found") {
        return value.map(|v| v >= 10.0).unwrap_or(true);
    }
    if lo.contains("maximum life") {
        return true;
    }
    if lo.contains("maximum mana") {
        return if lo.contains('%') {
            value.map(|v| v >= 5.0).unwrap_or(true)
        } else {
            value.map(|v| v >= 35.0).unwrap_or(true)
        };
    }
    if lo.contains("mana regeneration") {
        return value.map(|v| v >= 20.0).unwrap_or(true);
    }
    if lo.contains("spirit") {
        return value.map(|v| v >= 10.0).unwrap_or(true);
    }
    if lo.contains("resistance") {
        return true;
    }
    if lo.contains("attack speed") || lo.contains("skill speed") || lo.contains("cast speed") {
        return value.map(|v| v >= 5.0).unwrap_or(true);
    }
    if lo.contains("block chance") {
        return value.map(|v| v >= 10.0).unwrap_or(true);
    }
    if lo.contains("cooldown recovery rate") || lo.contains("area of effect") {
        return value.map(|v| v >= 10.0).unwrap_or(true);
    }
    if lo.contains("ailment") && (lo.contains("magnitude") || lo.contains("faster")) {
        return value.map(|v| v >= 10.0).unwrap_or(true);
    }
    if lo.contains("energy shield") {
        return if lo.contains("recharge") {
            value.map(|v| v >= 20.0).unwrap_or(true)
        } else {
            value.map(|v| v >= 15.0).unwrap_or(true)
        };
    }
    if lo.contains("evasion") || lo.contains("armour") {
        return value.map(|v| v >= 25.0).unwrap_or(true);
    }
    if lo.contains("physical damage") {
        return value.map(|v| v >= 20.0).unwrap_or(true);
    }
    if lo.contains("damage")
        && (lo.contains("fire")
            || lo.contains("cold")
            || lo.contains("lightning")
            || lo.contains("chaos")
            || lo.contains("elemental")
            || lo.contains("projectile")
            || lo.contains("melee")
            || lo.contains("attack")
            || lo.contains("spell")
            || lo.contains("totem")
            || lo.contains("area")
            || lo.contains("minion"))
    {
        return value.map(|v| v >= 20.0).unwrap_or(false);
    }
    if lo.contains("all attributes") {
        return value.map(|v| v >= 8.0).unwrap_or(true);
    }
    if !lo.contains("per ")
        && (lo.contains("to strength")
            || lo.contains("to dexterity")
            || lo.contains("to intelligence")
            || lo.contains("and strength")
            || lo.contains("and dexterity")
            || lo.contains("and intelligence"))
    {
        return value.map(|v| v >= 18.0).unwrap_or(false);
    }
    lo.contains("allies in your presence") || lo.contains("minion")
}

fn compute_mod_bounds(
    raw_val: Option<f64>,
    inverted: bool,
    trade_text: &str,
    raw_line: &str,
) -> (
    Option<f64>,
    bool,
    Option<f64>,
    Option<f64>,
    Option<f64>,
    Option<f64>,
) {
    match (raw_val, inverted) {
        (None, inv) => (None, inv, None, None, None, None),
        (Some(v), true) => {
            if v < 0.0 {
                return compute_mod_bounds(Some(-v), false, trade_text, raw_line);
            }
            // Inverse stat (e.g. `20% reduced Attribute Requirements` -> `#% increased ...` with `max: -20`, relaxed `-17`, C4!)
            let neg = -v;
            let exact = (neg * 10.0).ceil() / 10.0;
            let is_int = (v - v.round()).abs() < 1e-6;
            let relaxed = if v > 0.0 && v < 10.0 && !is_int {
                let r = ((v * 0.85) * 10.0).floor() / 10.0;
                if r > 0.0 {
                    -r
                } else {
                    exact
                }
            } else if v > 0.0 {
                -((v * 0.85).floor().max(1.0))
            } else {
                exact
            };
            (Some(neg), true, None, None, Some(exact), Some(relaxed))
        }
        (Some(v), false) => {
            let exact = (v * 10.0).floor() / 10.0;
            let text_lo = format!("{} {}", trade_text, raw_line).to_ascii_lowercase();
            let is_int = (v - v.round()).abs() < 1e-6;

            let relaxed = if text_lo.contains("movement speed") && !text_lo.contains("penalty") {
                if v >= 35.0 {
                    35.0
                } else if v >= 30.0 {
                    30.0
                } else if v >= 25.0 {
                    25.0
                } else if v >= 20.0 {
                    20.0
                } else if v > 0.0 {
                    (v * 0.85).floor().max(1.0)
                } else {
                    exact
                }
            } else {
                let is_explicit_chase = text_lo.contains("level of")
                    || text_lo.contains("additional arrow")
                    || text_lo.contains("additional projectile")
                    || text_lo.contains("additional bolt")
                    || text_lo.contains("additional curse")
                    || text_lo.contains("charm slot")
                    || text_lo.contains("maximum summoned")
                    || text_lo.contains("cooldown use")
                    || text_lo.contains("sockets");
                let is_small_discrete_chase = is_int
                    && (1.0..=6.0).contains(&v)
                    && (is_explicit_chase
                        || text_lo.contains("additional")
                        || text_lo.contains("maximum")
                        || text_lo.contains("spirit")
                        || text_lo.contains("socket"));
                if (is_int && (1.0..=10.0).contains(&v) && is_explicit_chase)
                    || is_small_discrete_chase
                {
                    v.round()
                } else if v > 0.0 && v < 10.0 && !is_int {
                    let r = ((v * 0.85) * 10.0).floor() / 10.0;
                    if r > 0.0 {
                        r
                    } else {
                        exact
                    }
                } else if v > 0.0 {
                    (v * 0.85).floor().max(1.0)
                } else if v < 0.0 {
                    // Negative stat (e.g. `-10% to all Elemental Resistances` or `-0.4% ...`): relax 15% worse!
                    if v > -10.0 && !is_int {
                        ((v * 1.15) * 10.0).floor() / 10.0
                    } else {
                        (v * 1.15).floor()
                    }
                } else {
                    0.0
                }
            };
            (Some(v), false, Some(exact), Some(relaxed), None, None)
        }
    }
}

pub fn is_elemental_resist_mod(m: &Trade2MatchedMod) -> bool {
    if m.category.eq_ignore_ascii_case("rune") || m.category.eq_ignore_ascii_case("enchant") {
        return false;
    }
    let lo = m.trade_text.to_ascii_lowercase();
    if lo.contains("maximum")
        || lo.contains("penetrates")
        || lo.contains("enemies")
        || lo.contains("enemy")
        || lo.contains("allies")
        || lo.contains("minion")
    {
        return false;
    }
    if lo.contains("chaos resistance") && !lo.contains(" and ") {
        return false;
    }
    lo.contains("to fire resistance")
        || lo.contains("to cold resistance")
        || lo.contains("to lightning resistance")
        || lo.contains("to all elemental resistances")
        || ((lo.contains("fire") || lo.contains("cold") || lo.contains("lightning"))
            && lo.contains(" and ")
            && lo.contains("resistance"))
}

fn default_mod_priority(m: &Trade2MatchedMod) -> i32 {
    let lo = format!("{} {}", m.trade_text, m.raw_line).to_ascii_lowercase();
    if lo.contains("level of") {
        return 100;
    }
    if lo.contains("additional arrow")
        || lo.contains("additional projectile")
        || lo.contains("additional bolt")
        || lo.contains("additional curse")
        || lo.contains("charm slot")
        || lo.contains("cooldown use")
        || lo.contains("maximum summoned")
        || (m.category.eq_ignore_ascii_case("enchant") && lo.contains("allocates "))
    {
        return 95;
    }
    if (lo.contains("movement speed") && !lo.contains("penalty"))
        || lo.contains("more spell")
        || lo.contains("spirit")
    {
        return 90;
    }
    if lo.contains("attack speed")
        || lo.contains("cast speed")
        || lo.contains("skill speed")
        || lo.contains("as extra ")
        || lo.contains("adds ")
        || (lo.contains("physical damage") && m.is_local)
    {
        return 85;
    }
    if lo.contains("critical") || lo.contains("rarity of items found") {
        return 80;
    }
    if lo.contains("maximum life")
        || lo.contains("energy shield")
        || lo.contains("runic ward")
        || lo.contains("chaos resistance")
    {
        return 75;
    }
    if lo.contains("maximum mana")
        || lo.contains("mana regeneration")
        || lo.contains("spell damage")
        || lo.contains("damage")
        || lo.contains("allies in your presence")
        || lo.contains("minion")
    {
        return 70;
    }
    if lo.contains("resistance")
        || lo.contains("block chance")
        || lo.contains("deflect")
        || lo.contains("leech")
    {
        return 65;
    }
    if lo.contains("evasion")
        || lo.contains("armour")
        || lo.contains("cooldown recovery")
        || lo.contains("area of effect")
        || lo.contains("ailment")
    {
        return 60;
    }
    if lo.contains("all attributes")
        || lo.contains("strength")
        || lo.contains("dexterity")
        || lo.contains("intelligence")
    {
        return 55;
    }
    50
}

static PSEUDO_RES_SINGLE_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)^([+-]?\d+(?:\.\d+)?)%\s+to\s+(fire|cold|lightning|chaos)\s+resistance$").unwrap()
});
static PSEUDO_RES_DUAL_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)^([+-]?\d+(?:\.\d+)?)%\s+to\s+(fire|cold|lightning|chaos)\s+and\s+(fire|cold|lightning|chaos)\s+resistances?$").unwrap()
});
static PSEUDO_RES_ALL_ELE_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)^([+-]?\d+(?:\.\d+)?)%\s+to\s+all\s+elemental\s+resistances$").unwrap()
});

fn count_item_ele_res_totals(parsed: &PobParsedItemInfo) -> (usize, f64) {
    let mut ele_res = 0.0_f64;
    let mut ele_res_sources = 0usize;
    for ml in &parsed.mod_lines {
        if ml.category.eq_ignore_ascii_case("rune") || ml.category.eq_ignore_ascii_case("enchant") {
            continue;
        }
        let clean = ATTACHED_RANGE_RE.replace_all(ml.line.trim(), "$1");
        let line = clean.trim();
        if let Some(c) = PSEUDO_RES_ALL_ELE_RE.captures(line) {
            if let Ok(v) = c[1].parse::<f64>() {
                ele_res += v * 3.0;
                ele_res_sources += 3;
            }
        } else if let Some(c) = PSEUDO_RES_DUAL_RE.captures(line) {
            if let Ok(v) = c[1].parse::<f64>() {
                for g in [&c[2], &c[3]] {
                    if !g.eq_ignore_ascii_case("chaos") {
                        ele_res += v;
                        ele_res_sources += 1;
                    }
                }
            }
        } else if let Some(c) = PSEUDO_RES_SINGLE_RE.captures(line) {
            if let Ok(v) = c[1].parse::<f64>() {
                if !c[2].eq_ignore_ascii_case("chaos") {
                    ele_res += v;
                    ele_res_sources += 1;
                }
            }
        }
    }
    (ele_res_sources, ele_res)
}

/// Placeholder-aligned scalar extractor (C2 fix!):
/// - `0` `#` in `entry.text` -> `None` (never attaches bogus `min` to boolean/fixed-number stats like Headhunter!)
/// - `# to #` in `entry.text` -> extracts `(\d+) to (\d+)` midpoint (ignoring trailing `per 20 Intelligence`!)
/// - `"an additional"` singular -> `Some(1.0)`
/// - Otherwise extracts ONLY the number aligned with `#`, skipping fixed literal digits in `entry.text` (e.g. `per 10 Dexterity`!).
pub fn extract_mod_scalar_value_for_entry(
    mod_line: &str,
    entry_text: &str,
    fixed_nums: &[String],
) -> Option<f64> {
    let hash_count = entry_text.chars().filter(|&c| c == '#').count();
    if hash_count == 0 {
        return None;
    }

    let cleaned = ATTACHED_RANGE_RE.replace_all(mod_line, "$1");
    let entry_lo = entry_text.to_ascii_lowercase();
    let line_lo = cleaned.to_ascii_lowercase();

    // Implied singular "an additional ..." -> 1.0 (C4)
    if line_lo.contains("an additional") && entry_lo.contains("# additional") {
        return Some(1.0);
    }

    // `# to #` damage/stat range -> exact midpoint of the `A to B` pair (C2!)
    if entry_lo.contains("# to #") {
        if let Some(caps) = RANGE_TO_RE.captures(&cleaned) {
            if let (Ok(a), Ok(b)) = (caps[1].parse::<f64>(), caps[2].parse::<f64>()) {
                return Some((a + b) / 2.0);
            }
        }
    }

    // Align with the literal prefix before the first `#` in `entry_text`
    let (entry_no_qual, _, _) = strip_qualifiers(entry_text);
    if let Some(hash_idx) = entry_no_qual.find('#') {
        let prefix = entry_no_qual[..hash_idx]
            .trim_end_matches('+')
            .trim_end_matches('-')
            .to_ascii_lowercase();
        let search_from = if prefix.trim().is_empty() {
            0
        } else if let Some(pos) = line_lo.find(prefix.trim()) {
            pos + prefix.trim().len()
        } else {
            0
        };
        if let Some(m) = NUM_RE.find(&cleaned[search_from..]) {
            if let Ok(v) = m.as_str().parse::<f64>() {
                return Some(v);
            }
        }
    }

    // Fallback: filter out known fixed literal numbers from `entry.text`
    let mut remaining_fixed: Vec<&str> = fixed_nums.iter().map(|s| s.as_str()).collect();
    let mut dynamic_nums: Vec<f64> = Vec::new();
    for m in NUM_RE.find_iter(&cleaned) {
        let raw_s = m.as_str().trim_start_matches('+');
        if let Some(pos) = remaining_fixed.iter().position(|&f| f == raw_s) {
            remaining_fixed.remove(pos);
            continue;
        }
        if let Ok(v) = m.as_str().parse::<f64>() {
            dynamic_nums.push(v);
        }
    }
    dynamic_nums.first().copied()
}

/// Guards Trade 2 upgrade queries against PoE 2 `1.0` dead (`weightVal = 0`) explicit slot mods
/// and cross-slot `#% more Spell Damage` hash mismatches (v7.0.8).
pub fn is_invalid_1_0_explicit_mod_for_category(trade_api_category: &str, stat_id: &str) -> bool {
    let cat = trade_api_category.trim().to_ascii_lowercase();
    if cat.is_empty() {
        return false;
    }
    // 1. Cross-slot `#% more Spell Damage` mismatch guard (explicit/fractured/crafted/desecrated)
    for (hash, expected_cat) in SLOT_SPECIFIC_STAT_HASHES {
        if stat_id.ends_with(hash) && cat != *expected_cat {
            return true;
        }
    }
    // 2. Dead PoE 2 1.0 `explicit.*` mods (`weightVal = 0` in Data/ModItem.lua);
    //    `rune.*` and `enchant.*` (e.g. rune.stat_2974417149, rune.stat_518292764) remain valid!
    if let Some(hash) = stat_id.strip_prefix("explicit.") {
        // Dead 1.0 explicit weapon flat crit (`#% to Critical Hit Chance`, weightVal={0,0} in ModItem.lua);
        // weapons roll `#% increased Critical Hit Chance` (explicit.stat_2375316951) while runes use rune.stat_518292764.
        if hash == "stat_518292764" && cat.starts_with("weapon.") {
            return true;
        }
        match cat.as_str() {
            "weapon.wand" | "weapon.staff" | "armour.focus" => {
                if matches!(
                    hash,
                    "stat_2974417149" // #% increased Spell Damage (legacy 0.1-0.4, weight=0 on Wand/Staff/Focus)
                        | "stat_3962278098" // #% increased Fire Damage (weight=0 on Wand/Staff/Focus)
                        | "stat_3291658075" // #% increased Cold Damage (weight=0 on Wand/Staff/Focus)
                        | "stat_2231156303" // #% increased Lightning Damage (weight=0 on Wand/Staff/Focus)
                        | "stat_736967255"  // #% increased Chaos Damage (weight=0 on Wand/Staff/Focus)
                        | "stat_2768835289" // #% increased Spell Physical Damage (weight=0 on Wand/Staff/Focus)
                ) {
                    return true;
                }
            }
            "accessory.ring" => {
                if hash == "stat_3489782002" {
                    // +# to maximum Energy Shield (weight=0 on Ring in 1.0)
                    return true;
                }
            }
            "accessory.belt" => {
                if hash == "stat_2582079000" {
                    // Has # Charm Slot (`AdditionalCharm1/2`, weightVal={0,0} on Belt in 1.0;
                    // Belts use `implicit.stat_1416292992` for Charm Slots)
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

/// Exiled Exchange 2-style Mod Matcher: maps every PoB2-parsed item mod line
/// against the full 9,497-entry official PoE 2 `trade2_stats.json` catalog!
/// Sums duplicate Trade 2 `stat_id`s (e.g. Pure + Hybrid Physical Damage), preserves exact
/// discrete chase integers & Movement Speed breakpoints, and guards against over-constraining
/// rare searches (swapping 2+ elemental resists to `pseudo_total_elemental_resistance` & capping
/// auto-checked mods to the top 5 highest-priority stats).
pub fn match_item_mods_to_trade2(parsed: &PobParsedItemInfo) -> Vec<Trade2MatchedMod> {
    let catalog = Trade2StatCatalog::global();
    let mut out: Vec<Trade2MatchedMod> = Vec::new();
    let mut seen_idx: HashMap<String, usize> = HashMap::new();
    let mut canonical_totals: Vec<Option<f64>> = Vec::new();
    let mut ever_inverted: Vec<bool> = Vec::new();
    let item_qual = item_qualifier_hint(parsed);
    let trade_cat = item_type_to_trade_category(&parsed.item_type, &parsed.sub_type);
    let trade_cat_opt = (!trade_cat.is_empty()).then_some(trade_cat);

    for ml in &parsed.mod_lines {
        let effective_cat = if ml.fractured {
            "fractured"
        } else if ml.desecrated {
            "desecrated"
        } else if ml.crafted {
            "crafted"
        } else {
            ml.category.as_str()
        };
        let prefer_local = should_prefer_local(parsed, &ml.line);
        if let Some((entry, inverted)) = catalog.find_stat(
            &ml.line,
            effective_cat,
            prefer_local,
            item_qual,
            trade_cat_opt,
        ) {
            let raw_val =
                extract_mod_scalar_value_for_entry(&ml.line, &entry.text, &entry.fixed_nums);
            if let Some(&idx) = seen_idx.get(&entry.id) {
                // Accumulate Pure + Hybrid mods mapping to the same Trade 2 stat_id in canonical sign
                // so opposing-sign sums cleanly flip bound direction (`min` <-> `max`) instead of locking!
                if let Some(add_v) = raw_val {
                    let prev_canon = canonical_totals[idx].unwrap_or(0.0);
                    let add_canon = if inverted { -add_v } else { add_v };
                    let summed_canon = prev_canon + add_canon;
                    canonical_totals[idx] = Some(summed_canon);
                    ever_inverted[idx] = ever_inverted[idx] || inverted;
                    let (eff_raw, eff_inverted) = if ever_inverted[idx] {
                        if summed_canon < 0.0 {
                            (-summed_canon, true)
                        } else {
                            (summed_canon, false)
                        }
                    } else {
                        (summed_canon, false)
                    };
                    let (value, bound_is_max, min_exact, min_relaxed, max_exact, max_relaxed) =
                        compute_mod_bounds(
                            Some(eff_raw),
                            eff_inverted,
                            &out[idx].trade_text,
                            &out[idx].raw_line,
                        );
                    out[idx].inverted = eff_inverted;
                    out[idx].value = value;
                    out[idx].bound_is_max = bound_is_max;
                    out[idx].min_exact = min_exact;
                    out[idx].min_relaxed = min_relaxed;
                    out[idx].max_exact = max_exact;
                    out[idx].max_relaxed = max_relaxed;
                    out[idx].raw_line = format!("{} + {}", out[idx].raw_line, ml.line);
                    out[idx].default_checked = out[idx].default_checked
                        || is_high_value_default_mod(&ml.line, effective_cat, Some(eff_raw));
                }
                continue;
            }

            let (value, bound_is_max, min_exact, min_relaxed, max_exact, max_relaxed) =
                compute_mod_bounds(raw_val, inverted, &entry.text, &ml.line);

            let idx = out.len();
            seen_idx.insert(entry.id.clone(), idx);
            canonical_totals.push(raw_val.map(|v| if inverted { -v } else { v }));
            ever_inverted.push(inverted);
            out.push(Trade2MatchedMod {
                stat_id: entry.id.clone(),
                trade_text: entry.text.clone(),
                raw_line: ml.line.clone(),
                category: effective_cat.to_string(),
                is_local: entry.is_local,
                inverted,
                bound_is_max,
                value,
                min_exact,
                min_relaxed,
                max_exact,
                max_relaxed,
                default_checked: is_high_value_default_mod(&ml.line, effective_cat, raw_val),
                mutated: ml.mutated,
            });
        }
    }

    // Over-constraint guard:
    // 1. If the item has >= 2 elemental resist sources (>= 20% total), defer to
    //    `pseudo.pseudo_total_elemental_resistance` instead of checking 2-3 individual resist AND lines.
    let (ele_sources, ele_total) = count_item_ele_res_totals(parsed);
    let pseudo_ele_valid = catalog.valid_ids.is_empty()
        || catalog.is_valid_stat_id("pseudo.pseudo_total_elemental_resistance");
    let use_pseudo_ele_res = ele_sources >= 2 && ele_total >= 20.0 && pseudo_ele_valid;
    if use_pseudo_ele_res {
        for m in &mut out {
            if m.default_checked && is_elemental_resist_mod(m) {
                m.default_checked = false;
            }
        }
    }

    // 2. Cap auto-checked mods to the top 5 highest-priority stats total (leaving 1 slot if pseudo ele res is active).
    let max_matched_checked = if use_pseudo_ele_res { 4 } else { 5 };
    let mut checked_indices: Vec<usize> = out
        .iter()
        .enumerate()
        .filter_map(|(i, m)| m.default_checked.then_some(i))
        .collect();
    if checked_indices.len() > max_matched_checked {
        checked_indices.sort_by(|&a, &b| {
            default_mod_priority(&out[b])
                .cmp(&default_mod_priority(&out[a]))
                .then_with(|| a.cmp(&b))
        });
        for &drop_idx in &checked_indices[max_matched_checked..] {
            out[drop_idx].default_checked = false;
        }
    }

    out
}

/// Builds suggested Exiled Exchange 2-style `equipment_filters` bounds (`dps`, `pdps`, `edps`, `aps`,
/// `crit`, `ar`, `ev`, `es`, `block`, `rune_sockets`) directly from PoB2's computed item properties.
pub fn build_equipment_filter_defaults(parsed: &PobParsedItemInfo) -> Vec<Trade2EquipmentFilterDefault> {
    let mut out = Vec::new();
    let round1 = |v: f64| (v * 10.0).floor() / 10.0;
    let relax_int = |v: f64| (v * 0.85).floor().max(1.0);
    let relax1 = |v: f64| ((v * 0.85) * 10.0).floor() / 10.0;

    if let Some(ref w) = parsed.weapon {
        if w.total_dps > 1.0 {
            out.push(Trade2EquipmentFilterDefault {
                key: "dps".to_string(),
                label: "Total DPS".to_string(),
                value: w.total_dps,
                min_exact: w.total_dps.floor(),
                min_relaxed: relax_int(w.total_dps),
                default_checked: false,
            });
        }
        if w.phys_dps > 1.0 && (w.total_dps - w.phys_dps).abs() > 1.0 {
            out.push(Trade2EquipmentFilterDefault {
                key: "pdps".to_string(),
                label: "Phys DPS".to_string(),
                value: w.phys_dps,
                min_exact: w.phys_dps.floor(),
                min_relaxed: relax_int(w.phys_dps),
                default_checked: false,
            });
        }
        if w.ele_dps > 1.0 {
            out.push(Trade2EquipmentFilterDefault {
                key: "edps".to_string(),
                label: "Ele DPS".to_string(),
                value: w.ele_dps,
                min_exact: w.ele_dps.floor(),
                min_relaxed: relax_int(w.ele_dps),
                default_checked: false,
            });
        }
        if w.attack_rate > 0.1 {
            out.push(Trade2EquipmentFilterDefault {
                key: "aps".to_string(),
                label: "APS".to_string(),
                value: w.attack_rate,
                min_exact: round1(w.attack_rate),
                min_relaxed: relax1(w.attack_rate),
                default_checked: false,
            });
        }
        if w.crit_chance > 0.1 {
            out.push(Trade2EquipmentFilterDefault {
                key: "crit".to_string(),
                label: "Crit %".to_string(),
                value: w.crit_chance,
                min_exact: round1(w.crit_chance),
                min_relaxed: relax1(w.crit_chance),
                default_checked: false,
            });
        }
    }

    if let Some(ref a) = parsed.armour {
        if a.armour > 0 {
            let v = a.armour as f64;
            out.push(Trade2EquipmentFilterDefault {
                key: "ar".to_string(),
                label: "Armour".to_string(),
                value: v,
                min_exact: v,
                min_relaxed: relax_int(v),
                default_checked: false,
            });
        }
        if a.evasion > 0 {
            let v = a.evasion as f64;
            out.push(Trade2EquipmentFilterDefault {
                key: "ev".to_string(),
                label: "Evasion".to_string(),
                value: v,
                min_exact: v,
                min_relaxed: relax_int(v),
                default_checked: false,
            });
        }
        if a.energy_shield > 0 {
            let v = a.energy_shield as f64;
            out.push(Trade2EquipmentFilterDefault {
                key: "es".to_string(),
                label: "Energy Shield".to_string(),
                value: v,
                min_exact: v,
                min_relaxed: relax_int(v),
                default_checked: false,
            });
        }
        if a.ward > 0 {
            let v = a.ward as f64;
            out.push(Trade2EquipmentFilterDefault {
                key: "ward".to_string(),
                label: "Runic Ward".to_string(),
                value: v,
                min_exact: v,
                min_relaxed: relax_int(v),
                default_checked: false,
            });
        }
        if a.block_chance > 0.5 {
            out.push(Trade2EquipmentFilterDefault {
                key: "block".to_string(),
                label: "Block %".to_string(),
                value: a.block_chance,
                min_exact: a.block_chance.floor(),
                min_relaxed: relax_int(a.block_chance),
                default_checked: false,
            });
        }
    }

    static FLAT_SPIRIT_MOD_RE: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r"(?i)^\+?(\d+(?:\.\d+)?)\s+to\s+(?:maximum\s+)?spirit$").unwrap()
    });
    let spirit_val = if parsed.spirit_value > 0 {
        parsed.spirit_value as f64
    } else if parsed.item_type.eq_ignore_ascii_case("Sceptre")
        || parsed.item_type.eq_ignore_ascii_case("Body Armour")
        || parsed.base_name.eq_ignore_ascii_case("Solar Amulet")
    {
        let mut sum = 0.0_f64;
        for ml in &parsed.mod_lines {
            if ml.category.eq_ignore_ascii_case("rune")
                || ml.category.eq_ignore_ascii_case("enchant")
            {
                continue;
            }
            let clean = ATTACHED_RANGE_RE.replace_all(ml.line.trim(), "$1");
            if let Some(caps) = FLAT_SPIRIT_MOD_RE.captures(clean.trim()) {
                if let Ok(v) = caps[1].parse::<f64>() {
                    if v.is_finite() && v > 0.0 {
                        sum += v;
                    }
                }
            }
        }
        sum
    } else {
        0.0
    };
    if spirit_val > 0.0 {
        out.push(Trade2EquipmentFilterDefault {
            key: "spirit".to_string(),
            label: "Spirit".to_string(),
            value: spirit_val,
            min_exact: spirit_val.floor(),
            min_relaxed: relax_int(spirit_val),
            default_checked: false,
        });
    }

    if parsed.sockets >= 2 {
        let v = parsed.sockets as f64;
        let is_two_socket_base = matches!(
            parsed.item_type.as_str(),
            "Body Armour"
                | "Crossbow"
                | "Bow"
                | "Quarterstaff"
                | "Warstaff"
                | "Staff"
                | "Staves"
                | "Two Hand Mace"
                | "Two Hand Sword"
                | "Two Hand Axe"
                | "Talisman"
                | "Trap"
        );
        let is_one_socket_base = matches!(
            parsed.item_type.as_str(),
            "Helmet"
                | "Gloves"
                | "Boots"
                | "Wand"
                | "Wands"
                | "Focus"
                | "Foci"
                | "Shield"
                | "Tower Shield"
                | "Crest Shield"
                | "Targe"
                | "Buckler"
                | "Sceptre"
                | "Spear"
                | "Flail"
                | "One Hand Mace"
                | "One Hand Sword"
                | "One Hand Axe"
                | "Dagger"
                | "Claw"
        );
        let has_extra_corrupted_sockets = (is_two_socket_base && parsed.sockets >= 3)
            || (is_one_socket_base && parsed.sockets >= 2);
        out.push(Trade2EquipmentFilterDefault {
            key: "rune_sockets".to_string(),
            label: "Sockets".to_string(),
            value: v,
            min_exact: v,
            min_relaxed: v,
            default_checked: has_extra_corrupted_sockets,
        });
    }

    out
}

/// Builds Exiled Exchange 2-style synthetic Pseudo stat filters (`Total Elemental Resistance`,
/// `Total Resistance`, `Total Life`, `Total Attributes`) validated against `trade2_stats.json`!
pub fn build_pseudo_mods_for_item(parsed: &PobParsedItemInfo) -> Vec<Trade2MatchedMod> {
    static RES_SINGLE_RE: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r"(?i)^([+-]?\d+(?:\.\d+)?)%\s+to\s+(fire|cold|lightning|chaos)\s+resistance$").unwrap()
    });
    static RES_DUAL_RE: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r"(?i)^([+-]?\d+(?:\.\d+)?)%\s+to\s+(fire|cold|lightning|chaos)\s+and\s+(fire|cold|lightning|chaos)\s+resistances?$").unwrap()
    });
    static RES_ALL_ELE_RE: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r"(?i)^([+-]?\d+(?:\.\d+)?)%\s+to\s+all\s+elemental\s+resistances$").unwrap()
    });
    static FLAT_LIFE_RE: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r"(?i)^([+-]?\d+(?:\.\d+)?)\s+to\s+maximum\s+life$").unwrap()
    });
    static ATTR_SINGLE_RE: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r"(?i)^([+-]?\d+(?:\.\d+)?)\s+to\s+(strength|dexterity|intelligence)$").unwrap()
    });
    static ATTR_DUAL_RE: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r"(?i)^([+-]?\d+(?:\.\d+)?)\s+to\s+(strength|dexterity|intelligence)\s+and\s+(strength|dexterity|intelligence)$").unwrap()
    });
    static ATTR_ALL_RE: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r"(?i)^([+-]?\d+(?:\.\d+)?)\s+to\s+all\s+attributes$").unwrap()
    });

    let mut ele_res = 0.0_f64;
    let mut ele_res_sources = 0usize;
    let mut chaos_res = 0.0_f64;
    let mut flat_life = 0.0_f64;
    let mut life_sources = 0usize;
    let mut str_total = 0.0_f64;
    let mut dex_total = 0.0_f64;
    let mut int_total = 0.0_f64;
    let mut attr_sources = 0usize;

    for ml in &parsed.mod_lines {
        // Exclude socketed runes & enchants so pseudo filters compare the item's intrinsic rolls cleanly
        if ml.category.eq_ignore_ascii_case("rune") || ml.category.eq_ignore_ascii_case("enchant") {
            continue;
        }
        let clean = ATTACHED_RANGE_RE.replace_all(ml.line.trim(), "$1");
        let line = clean.trim();

        if let Some(c) = RES_ALL_ELE_RE.captures(line) {
            if let Ok(v) = c[1].parse::<f64>() {
                ele_res += v * 3.0;
                ele_res_sources += 3;
            }
        } else if let Some(c) = RES_DUAL_RE.captures(line) {
            if let Ok(v) = c[1].parse::<f64>() {
                for g in [&c[2], &c[3]] {
                    if g.eq_ignore_ascii_case("chaos") {
                        chaos_res += v;
                    } else {
                        ele_res += v;
                        ele_res_sources += 1;
                    }
                }
            }
        } else if let Some(c) = RES_SINGLE_RE.captures(line) {
            if let Ok(v) = c[1].parse::<f64>() {
                if c[2].eq_ignore_ascii_case("chaos") {
                    chaos_res += v;
                } else {
                    ele_res += v;
                    ele_res_sources += 1;
                }
            }
        } else if let Some(c) = FLAT_LIFE_RE.captures(line) {
            if let Ok(v) = c[1].parse::<f64>() {
                flat_life += v;
                life_sources += 1;
            }
        } else if let Some(c) = ATTR_ALL_RE.captures(line) {
            if let Ok(v) = c[1].parse::<f64>() {
                str_total += v;
                dex_total += v;
                int_total += v;
                attr_sources += 3;
            }
        } else if let Some(c) = ATTR_DUAL_RE.captures(line) {
            if let Ok(v) = c[1].parse::<f64>() {
                for g in [&c[2], &c[3]] {
                    match g.to_ascii_lowercase().as_str() {
                        "strength" => str_total += v,
                        "dexterity" => dex_total += v,
                        "intelligence" => int_total += v,
                        _ => {}
                    }
                    attr_sources += 1;
                }
            }
        } else if let Some(c) = ATTR_SINGLE_RE.captures(line) {
            if let Ok(v) = c[1].parse::<f64>() {
                match c[2].to_ascii_lowercase().as_str() {
                    "strength" => str_total += v,
                    "dexterity" => dex_total += v,
                    "intelligence" => int_total += v,
                    _ => {}
                }
                attr_sources += 1;
            }
        }
    }

    let catalog = Trade2StatCatalog::global();
    let mut out = Vec::new();
    let mut push_pseudo = |id: &str, text: &str, label: String, val: f64, checked: bool| {
        if !catalog.valid_ids.is_empty() && !catalog.is_valid_stat_id(id) {
            return;
        }
        let exact = val.floor();
        let relaxed = (val * 0.85).floor().max(1.0);
        out.push(Trade2MatchedMod {
            stat_id: id.to_string(),
            trade_text: text.to_string(),
            raw_line: label,
            category: "pseudo".to_string(),
            is_local: false,
            inverted: false,
            bound_is_max: false,
            value: Some(val),
            min_exact: Some(exact),
            min_relaxed: Some(relaxed),
            max_exact: None,
            max_relaxed: None,
            default_checked: checked,
            mutated: false,
        });
    };

    if ele_res_sources >= 2 && ele_res >= 20.0 {
        push_pseudo(
            "pseudo.pseudo_total_elemental_resistance",
            "+#% total Elemental Resistance",
            format!("+{:.0}% total Elemental Resistance", ele_res),
            ele_res,
            true,
        );
    }
    if chaos_res > 0.0 && ele_res > 0.0 {
        let total_res = ele_res + chaos_res;
        push_pseudo(
            "pseudo.pseudo_total_resistance",
            "+#% total Resistance",
            format!("+{:.0}% total Resistance (incl. Chaos)", total_res),
            total_res,
            false,
        );
    }
    // In PoE 2, Strength grants +2 maximum Life per point (GGG Trade 2 pseudo_total_life includes Str*2, incl. negative Str!)
    let total_life = flat_life + (str_total * 2.0);
    if (flat_life > 0.0 && str_total != 0.0) || life_sources >= 2 {
        if total_life >= 25.0 {
            let label = if str_total != 0.0 {
                format!("+{:.0} total maximum Life (incl. Str)", total_life)
            } else {
                format!("+{:.0} total maximum Life", total_life)
            };
            push_pseudo(
                "pseudo.pseudo_total_life",
                "+# total maximum Life",
                label,
                total_life,
                false,
            );
        }
    }
    let total_attrs = str_total + dex_total + int_total;
    if attr_sources >= 2 && total_attrs >= 20.0 {
        push_pseudo(
            "pseudo.pseudo_total_attributes",
            "+# total to Attributes",
            format!("+{:.0} total to Attributes", total_attrs),
            total_attrs,
            false,
        );
    }

    out
}
