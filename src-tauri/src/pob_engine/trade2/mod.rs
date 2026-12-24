//! Official Path of Exile 2 Trade 2 Stat Index, Weighted Query Generator,
//! Exiled Exchange 2-style Mod Matcher, and Real PoB2 Slot/Unique Advisors.
//!
//! Powered by:
//! - `pob2-runtime/bundle/trade2_stats.json` (9,497 official PoE 2 Trade 2 stat IDs)
//! - Warm embedded PoB2 `compute_slot_weights` (`Data/QueryMods.lua` + `GetMiscCalculator`)
//! - Warm embedded PoB2 `simulate_uniques` (`main.uniqueDB`, 507 PoE 2 uniques)

mod catalog;
mod matching;
mod query;
mod shopper;

pub use catalog::*;
pub use matching::*;
pub use query::*;
pub use shopper::*;

#[cfg(test)]
mod tests;

use super::types::{PobStatWeight, PobUniqueRecommendation};
use once_cell::sync::Lazy;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

pub(super) static NUM_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"[+-]?\d+(?:\.\d+)?").unwrap());
// Strip Ctrl+Alt+C roll ranges `(40-49)` ONLY when immediately attached to a rolled digit (L4!)
pub(super) static ATTACHED_RANGE_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(\d+(?:\.\d+)?)\([+-]?\d+(?:\.\d+)?-[+-]?\d+(?:\.\d+)?\)").unwrap());

/// PoE 2 1.0 identical-text stat hashes that belong strictly to a single Trade 2 item category
/// with NO qualifier in `trade2_stats.json` (v7.0.8/v7.0.9).
pub(super) const SLOT_SPECIFIC_STAT_HASHES: &[(&str, &str)] = &[
    ("stat_2886964002", "weapon.staff"), // #% more Spell Damage (Staff ONLY: 32-99% + 11-40% hybrid)
    ("stat_586295982", "weapon.wand"),   // #% more Spell Damage (Wand ONLY: 20-57% + 9-28% hybrid)
    ("stat_3217704906", "armour.focus"), // #% more Spell Damage (Focus ONLY: 10-21%)
    ("stat_1727490735", "weapon.wand"),  // #% more Spell Fire Damage (Wand ONLY)
    ("stat_2819922232", "weapon.staff"), // #% more Spell Fire Damage (Staff ONLY)
];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Trade2MatchedMod {
    pub stat_id: String,
    pub trade_text: String,
    pub raw_line: String,
    pub category: String,
    pub is_local: bool,
    pub inverted: bool,
    pub bound_is_max: bool,
    pub value: Option<f64>,
    pub min_exact: Option<f64>,
    pub min_relaxed: Option<f64>,
    pub max_exact: Option<f64>,
    pub max_relaxed: Option<f64>,
    pub default_checked: bool,
    #[serde(default)]
    pub mutated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Trade2MinMax {
    #[serde(default)]
    pub min: Option<f64>,
    #[serde(default)]
    pub max: Option<f64>,
}

impl Trade2MinMax {
    fn to_json_value(&self) -> Option<Value> {
        let mut m = Map::new();
        if let Some(mn) = self.min.filter(|v| v.is_finite()) {
            m.insert("min".to_string(), json!(mn));
        }
        if let Some(mx) = self.max.filter(|v| v.is_finite()) {
            m.insert("max".to_string(), json!(mx));
        }
        if m.is_empty() {
            None
        } else {
            Some(Value::Object(m))
        }
    }
}

/// Official PoE 2 Trade 2 `filters.equipment_filters.filters` fields
/// (verified against `https://www.pathofexile.com/api/trade2/data/filters`).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Trade2EquipmentFilters {
    #[serde(default)]
    pub dps: Option<Trade2MinMax>,
    #[serde(default)]
    pub pdps: Option<Trade2MinMax>,
    #[serde(default)]
    pub edps: Option<Trade2MinMax>,
    #[serde(default)]
    pub aps: Option<Trade2MinMax>,
    #[serde(default)]
    pub crit: Option<Trade2MinMax>,
    #[serde(default)]
    pub ar: Option<Trade2MinMax>,
    #[serde(default)]
    pub ev: Option<Trade2MinMax>,
    #[serde(default)]
    pub es: Option<Trade2MinMax>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ward: Option<Trade2MinMax>,
    #[serde(default)]
    pub block: Option<Trade2MinMax>,
    #[serde(default)]
    pub spirit: Option<Trade2MinMax>,
    #[serde(default, alias = "rune_sockets")]
    pub rune_sockets: Option<Trade2MinMax>,
}

impl Trade2EquipmentFilters {
    pub fn to_filter_map(&self) -> Map<String, Value> {
        let mut out = Map::new();
        let pairs: [(&str, &Option<Trade2MinMax>); 12] = [
            ("dps", &self.dps),
            ("pdps", &self.pdps),
            ("edps", &self.edps),
            ("aps", &self.aps),
            ("crit", &self.crit),
            ("ar", &self.ar),
            ("ev", &self.ev),
            ("es", &self.es),
            ("ward", &self.ward),
            ("block", &self.block),
            ("spirit", &self.spirit),
            ("rune_sockets", &self.rune_sockets),
        ];
        for (k, opt) in pairs {
            if let Some(mm) = opt {
                if let Some(v) = mm.to_json_value() {
                    out.insert(k.to_string(), v);
                }
            }
        }
        out
    }

    pub fn is_empty(&self) -> bool {
        self.to_filter_map().is_empty()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Trade2EquipmentFilterDefault {
    pub key: String,
    pub label: String,
    pub value: f64,
    pub min_exact: f64,
    pub min_relaxed: f64,
    pub default_checked: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Trade2SelectedMod {
    pub stat_id: String,
    #[serde(default)]
    pub min: Option<f64>,
    #[serde(default)]
    pub max: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Trade2PriceCheckOptions {
    #[serde(default)]
    pub status_mode: Option<String>,
    #[serde(default)]
    pub corrupted: Option<bool>,
    #[serde(default)]
    pub sanctified: Option<bool>,
    #[serde(default)]
    pub ilvl_min: Option<u32>,
    #[serde(default)]
    pub quality_min: Option<u32>,
    #[serde(default)]
    pub any_explicit: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Trade2QueryOptions {
    #[serde(default)]
    pub max_level: Option<u32>,
    #[serde(default)]
    pub max_price: Option<u32>,
    /// `None` = Exalted Orb Equivalent across all currencies (matches PoB2 TradeQueryGenerator, M4!).
    #[serde(default)]
    pub max_price_currency: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub min_weight: Option<f64>,
    #[serde(default)]
    pub non_unique_only: bool,
    #[serde(default)]
    pub exclude_corrupted: bool,
    #[serde(default)]
    pub base_type: Option<String>,
    #[serde(default)]
    pub unique_name: Option<String>,
    #[serde(default)]
    pub min_spirit: Option<f64>,
    #[serde(default)]
    pub sort_price_asc: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShopperWantedMod {
    pub stat_id: String,
    pub label: String,
    #[serde(default)]
    pub min: Option<f64>,
    #[serde(default)]
    pub max: Option<f64>,
    pub raw_term: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShopperParsedIntent {
    pub prompt: String,
    pub slot: String,
    pub slot_explicit: bool,
    pub item_category: Option<String>,
    pub trade_api_category: Option<String>,
    pub base_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unique_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_spirit: Option<f64>,
    pub mode: Option<String>,
    pub max_price_ex: Option<f64>,
    pub max_req_level: Option<u32>,
    pub level_explicit: bool,
    pub instant_buyout_only: bool,
    pub exclude_corrupted: bool,
    pub non_unique_only: bool,
    pub sort_by: Option<String>,
    pub sort_price_asc: bool,
    pub party_mode: bool,
    pub party_reason: Option<String>,
    pub wanted_mods: Vec<ShopperWantedMod>,
    pub filter_pills: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Trade2GeneratedQuery {
    pub url: String,
    pub query_json: Value,
    pub filter_count: usize,
    pub complexity_used: usize,
    pub trade_api_category: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SlotPriorityEntry {
    pub rank: usize,
    pub slot_name: String,
    pub equipped_name: String,
    pub item_category: String,
    pub trade_api_category: String,
    pub headroom_score: f64,
    pub current_dps_contribution_pct: f64,
    pub current_ehp_contribution_pct: f64,
    pub reason: String,
    pub top_mods: Vec<PobStatWeight>,
    pub trade_url: String,
    pub trade_query_json: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SlotPriorityAdvisorResult {
    pub mode: String,
    pub league: String,
    pub worst_bottleneck: String,
    pub slots: Vec<SlotPriorityEntry>,
    pub calc_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnrichedUniqueRecommendation {
    #[serde(flatten)]
    pub base: PobUniqueRecommendation,
    pub price_exalted: Option<f64>,
    pub price_divine: Option<f64>,
    pub price_display: String,
    pub trade_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnrichedUniqueAdvisorResult {
    pub league: String,
    pub evaluated_count: u32,
    pub upgrade_count: u32,
    pub recommendations: Vec<EnrichedUniqueRecommendation>,
    pub calc_ms: u64,
}

/// RFC 3986 percent-encoder for query parameters & path segments (zero external deps).
pub fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 3 / 2);
    for b in input.as_bytes() {
        match *b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char);
            }
            _ => {
                out.push_str(&format!("%{:02X}", b));
            }
        }
    }
    out
}

/// Maps PoB2 `itemType` + `subType` into official PoE 2 Trade 2 `type_filters.filters.category.option` (L2).
pub fn item_type_to_trade_category(item_type: &str, sub_type: &str) -> &'static str {
    match item_type {
        "Crossbow" => "weapon.crossbow",
        "Bow" => "weapon.bow",
        "Quarterstaff" | "Warstaff" => "weapon.warstaff",
        "Staff" if sub_type.eq_ignore_ascii_case("Warstaff") => "weapon.warstaff",
        "Staff" | "Staves" => "weapon.staff",
        "Wand" | "Wands" => "weapon.wand",
        "Sceptre" => "weapon.sceptre",
        "Spear" => "weapon.spear",
        "Flail" => "weapon.flail",
        "Trap" => "weapon.trap",
        "Talisman" => "weapon.talisman",
        "Fishing Rod" => "weapon.rod",
        "One Hand Mace" => "weapon.onemace",
        "Two Hand Mace" => "weapon.twomace",
        "One Hand Sword" => "weapon.onesword",
        "Two Hand Sword" => "weapon.twosword",
        "One Hand Axe" => "weapon.oneaxe",
        "Two Hand Axe" => "weapon.twoaxe",
        "Dagger" => "weapon.dagger",
        "Claw" => "weapon.claw",
        "Shield" if sub_type.eq_ignore_ascii_case("Evasion") => "armour.buckler",
        "Shield" | "Tower Shield" | "Crest Shield" | "Targe" => "armour.shield",
        "Buckler" => "armour.buckler",
        "Focus" | "Foci" => "armour.focus",
        "Quiver" => "armour.quiver",
        "Helmet" => "armour.helmet",
        "Body Armour" => "armour.chest",
        "Gloves" => "armour.gloves",
        "Boots" => "armour.boots",
        "Amulet" => "accessory.amulet",
        "Ring" => "accessory.ring",
        "Belt" => "accessory.belt",
        "Jewel" => "jewel",
        "Flask" if sub_type.eq_ignore_ascii_case("Life") => "flask.life",
        "Flask" if sub_type.eq_ignore_ascii_case("Mana") => "flask.mana",
        "Flask" | "Charm" => "flask",
        _ => "",
    }
}
