//! Official Path of Exile 2 Trade 2 Stat Index, Weighted Query Generator,
//! Exiled Exchange 2-style Mod Matcher, and Real PoB2 Slot/Unique Advisors.
//!
//! Powered by:
//! - `pob2-runtime/bundle/trade2_stats.json` (9,497 official PoE 2 Trade 2 stat IDs)
//! - Warm embedded PoB2 `compute_slot_weights` (`Data/QueryMods.lua` + `GetMiscCalculator`)
//! - Warm embedded PoB2 `simulate_uniques` (`main.uniqueDB`, 507 PoE 2 uniques)

use super::resolve_pob2_bundle_dir;
use super::types::*;
use super::worker::PoBEngineHandle;
use crate::state::PriceCache;
use once_cell::sync::Lazy;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

static NUM_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"[+-]?\d+(?:\.\d+)?").unwrap());
static WS_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"\s+").unwrap());
// Strip Ctrl+Alt+C roll ranges `(40-49)` ONLY when immediately attached to a rolled digit (L4!)
static ATTACHED_RANGE_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(\d+(?:\.\d+)?)\([+-]?\d+(?:\.\d+)?-[+-]?\d+(?:\.\d+)?\)").unwrap());
// Unrolled range e.g. `+(50-70)` -> `+#` (L4!)
static UNROLLED_RANGE_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"\([+-]?\d+(?:\.\d+)?-[+-]?\d+(?:\.\d+)?\)").unwrap());
static RANGE_TO_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)([+-]?\d+(?:\.\d+)?)\s+to\s+([+-]?\d+(?:\.\d+)?)").unwrap());

/// Unlabeled local stat hashes in `trade2_stats.json` that share identical text with global stats (M2 + v7.0.9).
const UNLABELED_LOCAL_STAT_HASHES: &[&str] = &[
    "stat_2375316951", // #% increased Critical Hit Chance (local martial weapon vs global stat_587431675)
    "stat_3984865854", // #% increased Spirit (local Sceptre vs global Chest stat_1416406066)
    "stat_774059442",  // # to maximum Runic Ward (local Armour vs global Amulet/Weapon stat_3336230913)
];

/// PoE 2 1.0 identical-text stat hashes that belong strictly to a single Trade 2 item category
/// with NO qualifier in `trade2_stats.json` (v7.0.8/v7.0.9).
const SLOT_SPECIFIC_STAT_HASHES: &[(&str, &str)] = &[
    ("stat_2886964002", "weapon.staff"), // #% more Spell Damage (Staff ONLY: 32-99% + 11-40% hybrid)
    ("stat_586295982", "weapon.wand"),   // #% more Spell Damage (Wand ONLY: 20-57% + 9-28% hybrid)
    ("stat_3217704906", "armour.focus"), // #% more Spell Damage (Focus ONLY: 10-21%)
    ("stat_1727490735", "weapon.wand"),  // #% more Spell Fire Damage (Wand ONLY)
    ("stat_2819922232", "weapon.staff"), // #% more Spell Fire Damage (Staff ONLY)
];

#[derive(Debug, Clone)]
pub struct Trade2StatEntry {
    pub id: String,
    pub text: String,
    pub group: String,
    pub is_local: bool,
    pub qualifier: Option<String>,
    /// Official Trade 2 category (e.g. `"weapon.wand"`, `"weapon.staff"`, `"armour.focus"`) when
    /// multiple identical-text hashes exist across different equipment slots (v7.0.8).
    pub slot_category: Option<&'static str>,
    /// Fixed literal numbers embedded inside `text` (e.g., `["10"]` in `"per 10 Dexterity"`, M3).
    pub fixed_nums: Vec<String>,
}

pub struct Trade2StatCatalog {
    pub total_entries: usize,
    pub valid_ids: HashSet<String>,
    /// Keyed by `(group_lower, normalized_template)` -> candidate entries.
    by_group_template: HashMap<(String, String), Vec<Trade2StatEntry>>,
    /// Fallback keyed by `normalized_template` across primary item groups.
    by_template: HashMap<String, Vec<Trade2StatEntry>>,
}

static GLOBAL_CATALOG: Lazy<RwLock<Option<Arc<Trade2StatCatalog>>>> =
    Lazy::new(|| RwLock::new(None));

fn empty_catalog() -> Trade2StatCatalog {
    Trade2StatCatalog {
        total_entries: 0,
        valid_ids: HashSet::new(),
        by_group_template: HashMap::new(),
        by_template: HashMap::new(),
    }
}

fn strip_qualifiers(raw: &str) -> (String, bool, Option<String>) {
    let mut s = raw.trim().to_string();
    let lo = s.to_ascii_lowercase();
    let is_local = lo.contains("(local)");
    let qualifier = if lo.contains("(jewel)") {
        Some("jewel".to_string())
    } else if lo.contains("(flask)") {
        Some("flask".to_string())
    } else if lo.contains("(charm)") {
        Some("charm".to_string())
    } else if lo.contains("(global)") {
        Some("global".to_string())
    } else {
        None
    };
    for q in [
        "(Local)", "(local)", "(Global)", "(global)", "(Jewel)", "(jewel)", "(Flask)", "(flask)",
        "(Charm)", "(charm)",
    ] {
        s = s.replace(q, "");
    }
    (s, is_local, qualifier)
}

fn normalize_stat_template(raw: &str) -> (String, bool, Option<String>) {
    let step1 = ATTACHED_RANGE_RE.replace_all(raw.trim(), "$1");
    let step2 = UNROLLED_RANGE_RE.replace_all(&step1, "#");
    let (no_qual, is_local, qualifier) = strip_qualifiers(&step2);

    // Replace numeric literals with canonical `#`
    let with_hash = NUM_RE.replace_all(&no_qual, "#");
    let mut canonical = WS_RE
        .replace_all(with_hash.trim(), " ")
        .to_ascii_lowercase();

    // Normalize sign prefixes (+# / -# -> #) and common singular/plural & "an additional" forms (C4/L4/v7.0.9)
    canonical = canonical.replace("+#", "#").replace("-#", "#");
    canonical = canonical
        .replace("an additional arrow", "# additional arrows")
        .replace("an additional curse", "# additional curses")
        .replace("an additional projectile", "# additional projectiles")
        .replace("loads # additional bolts", "loads an additional bolt")
        .replace("cooldown uses", "cooldown use")
        .replace("charm slots", "charm slot")
        .replace("metres to dodge roll", "metre to dodge roll")
        .replace("charms gain # charges per second", "charms gain # charge per second")
        .replace(" for # seconds", " for # second");

    (canonical, is_local, qualifier)
}

fn swap_antonym_template(tpl: &str) -> Option<String> {
    let pairs = [
        ("reduced", "increased"),
        ("increased", "reduced"),
        ("less", "more"),
        ("more", "less"),
        ("slower", "faster"),
        ("faster", "slower"),
    ];
    for (from, to) in pairs {
        if tpl.contains(from) {
            return Some(tpl.replacen(from, to, 1));
        }
    }
    None
}

fn extract_fixed_nums_from_catalog_text(text: &str) -> Vec<String> {
    let (no_qual, _, _) = strip_qualifiers(text);
    NUM_RE
        .find_iter(&no_qual)
        .map(|m| m.as_str().trim_start_matches('+').to_string())
        .collect()
}

fn mod_line_contains_fixed_nums(mod_line: &str, fixed_nums: &[String]) -> bool {
    if fixed_nums.is_empty() {
        return true;
    }
    let clean = ATTACHED_RANGE_RE.replace_all(mod_line, "$1");
    let line_nums: Vec<String> = NUM_RE
        .find_iter(&clean)
        .map(|m| m.as_str().trim_start_matches('+').to_string())
        .collect();
    fixed_nums.iter().all(|req| line_nums.iter().any(|n| n == req))
}

impl Trade2StatCatalog {
    /// Returns the loaded catalog without permanently poisoning if the bundle is temporarily missing,
    /// and supports atomic hot-reload via `reload_from_bundle_dir` (v5.2 Pass 2!).
    pub fn global() -> Arc<Trade2StatCatalog> {
        if let Ok(guard) = GLOBAL_CATALOG.read() {
            if let Some(ref cat) = *guard {
                return Arc::clone(cat);
            }
        }
        let loaded = Self::load_from_bundle();
        if loaded.total_entries > 0 {
            let arc = Arc::new(loaded);
            if let Ok(mut guard) = GLOBAL_CATALOG.write() {
                *guard = Some(Arc::clone(&arc));
            }
            return arc;
        }
        Arc::new(empty_catalog())
    }

    /// Explicitly initializes or hot-reloads the global catalog from a known bundle directory.
    pub fn init_from_bundle_dir(bundle_dir: &Path) -> bool {
        Self::reload_from_bundle_dir(bundle_dir)
    }

    pub fn reload_from_bundle_dir(bundle_dir: &Path) -> bool {
        let loaded = Self::load_from_path(&bundle_dir.join("trade2_stats.json"));
        if loaded.total_entries > 0 {
            if let Ok(mut guard) = GLOBAL_CATALOG.write() {
                *guard = Some(Arc::new(loaded));
            }
            true
        } else {
            false
        }
    }

    pub fn load_from_bundle() -> Self {
        match resolve_pob2_bundle_dir() {
            Some(b) => Self::load_from_path(&b.join("trade2_stats.json")),
            None => empty_catalog(),
        }
    }

    pub fn load_from_path(stats_path: &Path) -> Self {
        let mut valid_ids = HashSet::new();
        let mut by_group_template: HashMap<(String, String), Vec<Trade2StatEntry>> = HashMap::new();
        let mut by_template: HashMap<String, Vec<Trade2StatEntry>> = HashMap::new();
        let mut total_entries = 0usize;

        let raw = std::fs::read_to_string(stats_path).unwrap_or_default();

        if let Ok(parsed) = serde_json::from_str::<Value>(&raw) {
            if let Some(groups) = parsed.get("result").and_then(|v| v.as_array()) {
                for g in groups {
                    let group_id = g
                        .get("id")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    if let Some(entries) = g.get("entries").and_then(|v| v.as_array()) {
                        for e in entries {
                            let Some(id) = e.get("id").and_then(|v| v.as_str()) else {
                                continue;
                            };
                            let Some(text) = e.get("text").and_then(|v| v.as_str()) else {
                                continue;
                            };
                            total_entries += 1;
                            valid_ids.insert(id.to_string());

                            let (tpl, mut is_local, qualifier) = normalize_stat_template(text);
                            if !is_local
                                && UNLABELED_LOCAL_STAT_HASHES.iter().any(|h| id.ends_with(h))
                            {
                                is_local = true;
                            }
                            let slot_category = SLOT_SPECIFIC_STAT_HASHES
                                .iter()
                                .find_map(|(h, cat)| if id.ends_with(h) { Some(*cat) } else { None });
                            let fixed_nums = extract_fixed_nums_from_catalog_text(text);
                            let rec = Trade2StatEntry {
                                id: id.to_string(),
                                text: text.to_string(),
                                group: group_id.clone(),
                                is_local,
                                qualifier,
                                slot_category,
                                fixed_nums,
                            };
                            by_group_template
                                .entry((group_id.clone(), tpl.clone()))
                                .or_default()
                                .push(rec.clone());
                            if matches!(
                                group_id.as_str(),
                                "explicit"
                                    | "implicit"
                                    | "rune"
                                    | "enchant"
                                    | "fractured"
                                    | "desecrated"
                                    | "crafted"
                            ) {
                                by_template.entry(tpl).or_default().push(rec);
                            }
                        }
                    }
                }
            }
        }

        Self {
            total_entries,
            valid_ids,
            by_group_template,
            by_template,
        }
    }

    pub fn is_valid_stat_id(&self, id: &str) -> bool {
        self.valid_ids.contains(id)
    }

    fn pick_best_candidate<'a>(
        cands: &'a [Trade2StatEntry],
        mod_line: &str,
        prefer_local: bool,
        item_qualifier: Option<&str>,
        trade_category: Option<&str>,
    ) -> Option<&'a Trade2StatEntry> {
        // Filter candidates whose fixed literal digits match mod_line (e.g. "per 20 Dexterity" vs "per 10 Dexterity", M3!)
        let matching_fixed: Vec<&Trade2StatEntry> = cands
            .iter()
            .filter(|c| mod_line_contains_fixed_nums(mod_line, &c.fixed_nums))
            .collect();
        let mut pool: Vec<&Trade2StatEntry> = if !matching_fixed.is_empty() {
            matching_fixed
        } else {
            cands.iter().collect()
        };

        // 0. Exact slot-specific stat hash match (PoE 2 1.0 `#% more Spell Damage`: Staff vs Wand vs Focus!)
        if let Some(cat) = trade_category.filter(|s| !s.is_empty()) {
            if let Some(hit) = pool
                .iter()
                .find(|c| c.slot_category == Some(cat) && c.is_local == prefer_local)
            {
                return Some(*hit);
            }
            if let Some(hit) = pool.iter().find(|c| c.slot_category == Some(cat)) {
                return Some(*hit);
            }
            // Exclude candidates pinned strictly to a different equipment slot when another candidate exists
            let non_conflicting: Vec<&Trade2StatEntry> = pool
                .iter()
                .copied()
                .filter(|c| c.slot_category.is_none() || c.slot_category == Some(cat))
                .collect();
            if !non_conflicting.is_empty() {
                pool = non_conflicting;
            }
        }

        // 1. Exact qualifier + local preference match
        if let Some(iq) = item_qualifier {
            if let Some(hit) = pool
                .iter()
                .find(|c| c.qualifier.as_deref() == Some(iq) && c.is_local == prefer_local)
            {
                return Some(*hit);
            }
            if let Some(hit) = pool.iter().find(|c| c.qualifier.as_deref() == Some(iq)) {
                return Some(*hit);
            }
        }
        // 2. Local preference match (avoiding Jewel/Flask/Charm-specific stats on regular gear!)
        if let Some(hit) = pool.iter().find(|c| {
            c.is_local == prefer_local
                && !matches!(c.qualifier.as_deref(), Some("jewel" | "flask" | "charm"))
        }) {
            return Some(*hit);
        }
        if let Some(hit) = pool.iter().find(|c| c.is_local == prefer_local) {
            return Some(*hit);
        }
        pool.first().copied()
    }

    fn lookup_template(
        &self,
        tpl: &str,
        mod_line: &str,
        primary_group: &str,
        prefer_local: bool,
        item_qualifier: Option<&str>,
        trade_category: Option<&str>,
    ) -> Option<&Trade2StatEntry> {
        if let Some(cands) = self
            .by_group_template
            .get(&(primary_group.to_string(), tpl.to_string()))
        {
            if let Some(hit) = Self::pick_best_candidate(
                cands,
                mod_line,
                prefer_local,
                item_qualifier,
                trade_category,
            ) {
                return Some(hit);
            }
        }
        if primary_group != "explicit" {
            if let Some(cands) = self
                .by_group_template
                .get(&("explicit".to_string(), tpl.to_string()))
            {
                if let Some(hit) = Self::pick_best_candidate(
                    cands,
                    mod_line,
                    prefer_local,
                    item_qualifier,
                    trade_category,
                ) {
                    return Some(hit);
                }
            }
        }
        if let Some(cands) = self.by_template.get(tpl) {
            return Self::pick_best_candidate(
                cands,
                mod_line,
                prefer_local,
                item_qualifier,
                trade_category,
            );
        }
        None
    }

    /// Resolves a single parsed PoE 2 mod line to `(Trade2StatEntry, inverted)` (supporting antonym swaps, C4!).
    pub fn find_stat(
        &self,
        mod_line: &str,
        category: &str,
        prefer_local: bool,
        item_qualifier: Option<&str>,
        trade_category: Option<&str>,
    ) -> Option<(&Trade2StatEntry, bool)> {
        let (tpl, _, _) = normalize_stat_template(mod_line);
        if tpl.is_empty() {
            return None;
        }

        let primary_group = match category.to_ascii_lowercase().as_str() {
            "implicit" => "implicit",
            "enchant" => "enchant",
            "rune" => "rune",
            "fractured" => "fractured",
            "desecrated" => "desecrated",
            "crafted" => "crafted",
            _ => "explicit",
        };

        if let Some(hit) = self.lookup_template(
            &tpl,
            mod_line,
            primary_group,
            prefer_local,
            item_qualifier,
            trade_category,
        ) {
            return Some((hit, false));
        }

        // Antonym-swap fallback for inverse stats (`reduced` <-> `increased`, `less` <-> `more`, `slower` <-> `faster`, C4!)
        if let Some(swapped) = swap_antonym_template(&tpl) {
            if let Some(hit) = self.lookup_template(
                &swapped,
                mod_line,
                primary_group,
                prefer_local,
                item_qualifier,
                trade_category,
            ) {
                return Some((hit, true));
            }
        }

        None
    }
}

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
        "Shield" => "armour.shield",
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

fn should_prefer_local(parsed: &PobParsedItemInfo, mod_line: &str) -> bool {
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
                    // Negative stat (e.g. `-10% to all Elemental Resistances`): relax 15% worse -> `-12` (C4!)
                    (v * 1.15).floor()
                } else {
                    0.0
                }
            };
            (Some(v), false, Some(exact), Some(relaxed), None, None)
        }
    }
}

fn is_elemental_resist_mod(m: &Trade2MatchedMod) -> bool {
    if m.category.eq_ignore_ascii_case("rune") || m.category.eq_ignore_ascii_case("enchant") {
        return false;
    }
    let lo = m.trade_text.to_ascii_lowercase();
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
    //    `rune.*` and `enchant.*` (e.g. rune.stat_2974417149) remain valid!
    if let Some(hash) = stat_id.strip_prefix("explicit.") {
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
    let mut raw_totals: Vec<Option<f64>> = Vec::new();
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
                // Accumulate Pure + Hybrid mods mapping to the same Trade 2 stat_id!
                if let Some(add_v) = raw_val {
                    let prev_signed = raw_totals[idx].unwrap_or(0.0);
                    let add_signed = if inverted == out[idx].inverted {
                        add_v
                    } else {
                        -add_v
                    };
                    let summed = prev_signed + add_signed;
                    raw_totals[idx] = Some(summed);
                    let (value, bound_is_max, min_exact, min_relaxed, max_exact, max_relaxed) =
                        compute_mod_bounds(
                            Some(summed),
                            out[idx].inverted,
                            &out[idx].trade_text,
                            &out[idx].raw_line,
                        );
                    out[idx].value = value;
                    out[idx].bound_is_max = bound_is_max;
                    out[idx].min_exact = min_exact;
                    out[idx].min_relaxed = min_relaxed;
                    out[idx].max_exact = max_exact;
                    out[idx].max_relaxed = max_relaxed;
                    out[idx].raw_line = format!("{} + {}", out[idx].raw_line, ml.line);
                    out[idx].default_checked = out[idx].default_checked
                        || is_high_value_default_mod(&ml.line, effective_cat, Some(summed));
                }
                continue;
            }

            let (value, bound_is_max, min_exact, min_relaxed, max_exact, max_relaxed) =
                compute_mod_bounds(raw_val, inverted, &entry.text, &ml.line);

            let idx = out.len();
            seen_idx.insert(entry.id.clone(), idx);
            raw_totals.push(raw_val);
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

/// Builds an official `pathofexile.com/trade2` Weighted Sum upgrade search query & URL
/// directly from PoB2's real marginal stat weights (`PobSlotWeightsResult`), strictly respecting
/// GGG's 200-point complexity budget and validating every stat ID against `trade2_stats.json`.
pub fn build_weighted_upgrade_query(
    weights: &PobSlotWeightsResult,
    league: &str,
    opts: &Trade2QueryOptions,
) -> Trade2GeneratedQuery {
    let catalog = Trade2StatCatalog::global();
    let status_opt = opts.status.as_deref().unwrap_or("securable");

    // GGG Trade 2 complexity budget: 200 max; baseline 54 (weight group) + 4 (type_filters) = 58
    let mut budget: i32 = 200 - 54 - 4;
    let mut filters = Map::new();

    // L1 fix: build type_filters independently so `non_unique_only` still applies even if category is empty
    let mut tf = Map::new();
    if !weights.trade_api_category.is_empty() {
        tf.insert(
            "category".to_string(),
            json!({ "option": weights.trade_api_category }),
        );
    }
    if opts.non_unique_only {
        tf.insert("rarity".to_string(), json!({ "option": "nonunique" }));
    }
    if !tf.is_empty() {
        filters.insert("type_filters".to_string(), json!({ "filters": tf }));
    }

    if let Some(max_lvl) = opts.max_level.filter(|&l| l > 0 && l < 100) {
        budget -= 3;
        filters.insert(
            "req_filters".to_string(),
            json!({ "disabled": false, "filters": { "lvl": { "max": max_lvl } } }),
        );
    }

    if let Some(max_p) = opts.max_price.filter(|&p| p > 0) {
        budget -= 3;
        // M4 fix: omit "option" when max_price_currency is None/empty so Trade 2 uses Exalted Orb Equivalent!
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
        budget -= 3;
        filters.insert(
            "misc_filters".to_string(),
            json!({ "disabled": false, "filters": { "corrupted": { "option": "false" } } }),
        );
    }

    let mut weight_filters: Vec<Value> = Vec::new();
    let mut seen_ids: HashSet<String> = HashSet::new();
    let mut top_sum: f64 = 0.0;

    for w in &weights.weights {
        if budget < 12 || weight_filters.len() >= 28 {
            break;
        }
        // M1 fix: guard finite floats AND check `rounded_w.abs() >= 0.01` BEFORE deducting budget or inserting seen_ids!
        if !w.total_gain_pct.is_finite()
            || !w.weight_per_point.is_finite()
            || !w.test_val.is_finite()
        {
            continue;
        }
        if w.total_gain_pct <= 0.05 || w.weight_per_point.abs() < 0.0001 {
            continue;
        }
        let rounded_w = (w.weight_per_point * 100.0).round() / 100.0;
        if rounded_w.abs() < 0.01 {
            continue;
        }
        if !catalog.valid_ids.is_empty() && !catalog.is_valid_stat_id(&w.stat_id) {
            continue;
        }
        if is_invalid_1_0_explicit_mod_for_category(&weights.trade_api_category, &w.stat_id) {
            continue;
        }
        if !seen_ids.insert(w.stat_id.clone()) {
            continue;
        }
        budget -= 4;
        if weight_filters.len() < 3 {
            // Signed product is always positive (negative test_val * negative weight_per_point > 0)
            top_sum += (w.test_val * rounded_w).max(0.0);
        }
        weight_filters.push(json!({
            "id": w.stat_id,
            "value": { "weight": rounded_w }
        }));
    }

    let min_w = opts
        .min_weight
        .filter(|v| v.is_finite() && *v >= 0.0)
        .unwrap_or_else(|| ((top_sum * 0.35).round()).max(1.0));

    let stats_arr = if !weight_filters.is_empty() {
        vec![json!({
            "type": "weight",
            "value": { "min": min_w },
            "filters": weight_filters
        })]
    } else {
        vec![json!({ "type": "and", "filters": [] })]
    };

    let sort_obj = if !weight_filters.is_empty() {
        json!({ "statgroup.0": "desc" })
    } else {
        json!({ "price": "asc" })
    };

    let mut query_inner = Map::new();
    query_inner.insert("status".to_string(), json!({ "option": status_opt }));
    if let Some(bt) = opts.base_type.as_deref().map(|s| s.trim()).filter(|s| !s.is_empty()) {
        query_inner.insert("type".to_string(), json!(bt));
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
        filter_count: weight_filters.len(),
        complexity_used: (200 - budget).max(0) as usize,
        trade_api_category: weights.trade_api_category.clone(),
    }
}

/// Builds a 100% GGG ToS-safe **unauthenticated (logged-out)** public Trade 2 API search query
/// for the On-Demand Market Upgrade Scanner (v5.2.3).
///
/// GGG's unauthenticated API rejects `type: "weight"` queries with HTTP 400 (`code: 2`,
/// "Query is too complex. Logging in will increase this limit."). Using a compact `type: "count"`
/// group over the top 6 highest-impact PoB2 stat IDs (`min: 2`) plus attack-weapon `dps: desc`
/// (or budget-bounded `price: desc`) stays comfortably inside guest complexity limits with ZERO
/// `POESESSID` or cookies while returning the strongest candidates for local PoB2 batch simulation!
pub fn build_public_market_upgrade_query(
    weights: &PobSlotWeightsResult,
    league: &str,
    opts: &Trade2QueryOptions,
) -> Trade2GeneratedQuery {
    let catalog = Trade2StatCatalog::global();
    let status_opt = opts.status.as_deref().unwrap_or("securable");

    let mut filters = Map::new();
    let mut tf = Map::new();
    if !weights.trade_api_category.is_empty() {
        tf.insert(
            "category".to_string(),
            json!({ "option": weights.trade_api_category }),
        );
    }
    if opts.non_unique_only {
        tf.insert("rarity".to_string(), json!({ "option": "nonunique" }));
    }
    if !tf.is_empty() {
        filters.insert("type_filters".to_string(), json!({ "filters": tf }));
    }

    if let Some(max_lvl) = opts.max_level.filter(|&l| l > 0 && l < 100) {
        filters.insert(
            "req_filters".to_string(),
            json!({ "disabled": false, "filters": { "lvl": { "max": max_lvl } } }),
        );
    }

    let has_budget = opts.max_price.filter(|&p| p > 0).is_some();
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

    let mut count_filters: Vec<Value> = Vec::new();
    let mut seen_ids: HashSet<String> = HashSet::new();
    for w in &weights.weights {
        if count_filters.len() >= 6 {
            break;
        }
        if !w.total_gain_pct.is_finite() || w.total_gain_pct <= 0.05 {
            continue;
        }
        if !catalog.valid_ids.is_empty() && !catalog.is_valid_stat_id(&w.stat_id) {
            continue;
        }
        if is_invalid_1_0_explicit_mod_for_category(&weights.trade_api_category, &w.stat_id) {
            continue;
        }
        if !seen_ids.insert(w.stat_id.clone()) {
            continue;
        }
        count_filters.push(json!({ "id": w.stat_id }));
    }

    let stats_arr = if !count_filters.is_empty() {
        let min_cnt = if count_filters.len() >= 3 { 2 } else { 1 };
        vec![json!({
            "type": "count",
            "value": { "min": min_cnt },
            "filters": count_filters
        })]
    } else {
        vec![json!({ "type": "and", "filters": [] })]
    };

    let cat_lo = weights.trade_api_category.to_ascii_lowercase();
    let is_attack_weapon = cat_lo.starts_with("weapon.")
        && !matches!(
            cat_lo.as_str(),
            "weapon.wand" | "weapon.sceptre" | "weapon.staff" | "weapon.rod"
        );
    let sort_obj = if opts.sort_price_asc {
        json!({ "price": "asc" })
    } else if is_attack_weapon {
        json!({ "dps": "desc" })
    } else if has_budget {
        json!({ "price": "desc" })
    } else {
        json!({ "price": "asc" })
    };

    let mut query_inner = Map::new();
    query_inner.insert("status".to_string(), json!({ "option": status_opt }));
    if let Some(bt) = opts.base_type.as_deref().map(|s| s.trim()).filter(|s| !s.is_empty()) {
        query_inner.insert("type".to_string(), json!(bt));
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
        filter_count: count_filters.len(),
        complexity_used: 8 + count_filters.len() * 4,
        trade_api_category: weights.trade_api_category.clone(),
    }
}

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
                let ex_v = if unit.starts_with("div") {
                    v * eff_div_ex
                } else if unit.starts_with("chaos") {
                    v * (eff_div_ex / eff_chaos_per_div)
                } else {
                    v
                };
                max_price_ex = Some((ex_v.clamp(1.0, 1_000_000.0) * 10.0).round() / 10.0);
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
    } else if let Some(ref ic) = item_category {
        filter_pills.push(ic.clone());
    } else {
        filter_pills.push(slot.clone());
    }
    if let Some(lvl) = max_req_level {
        filter_pills.push(format!("<= Lv {lvl}"));
    }
    if let Some(px) = max_price_ex {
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
        unique_name,
        min_spirit,
        mode,
        max_price_ex,
        max_req_level,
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

/// Builds a 100% GGG ToS-safe public Trade 2 query for Omen's Smart Item Shopper (v7.1.0).
/// Supports Instant Buyout Only (`securable` default), exact `base_type`, uncorrupted filter,
/// explicit `wanted_mods` (`type: "and"`, up to 6 verified PoE 2 `1.0` stat IDs), or PoB2 slot-weight fallback!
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
    let min_spirit = opts.min_spirit.filter(|v| v.is_finite() && *v > 0.0);

    if unique_name.is_none() && min_spirit.is_none() && wanted_mods.is_empty() {
        if let Some(w) = fallback_weights {
            return build_public_market_upgrade_query(w, league, opts);
        }
    }

    let catalog = Trade2StatCatalog::global();
    let status_opt = opts.status.as_deref().unwrap_or("securable");

    let mut filters = Map::new();
    let mut tf = Map::new();
    if let Some(_) = unique_name {
        tf.insert("rarity".to_string(), json!({ "option": "unique" }));
    } else {
        if !trade_api_category.is_empty() {
            tf.insert("category".to_string(), json!({ "option": trade_api_category }));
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

    if let Some(max_lvl) = opts.max_level.filter(|&l| l > 0 && l < 100) {
        filters.insert(
            "req_filters".to_string(),
            json!({ "disabled": false, "filters": { "lvl": { "max": max_lvl } } }),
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
        if !catalog.valid_ids.is_empty() && !catalog.is_valid_stat_id(&wm.stat_id) {
            continue;
        }
        if unique_name.is_none()
            && !trade_api_category.is_empty()
            && is_invalid_1_0_explicit_mod_for_category(trade_api_category, &wm.stat_id)
        {
            continue;
        }
        if !seen_ids.insert(wm.stat_id.clone()) {
            continue;
        }
        let mut f_obj = Map::new();
        f_obj.insert("id".to_string(), json!(wm.stat_id));
        let mut val_obj = Map::new();
        if let Some(mn) = wm.min.filter(|v| v.is_finite()) {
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

    let cat_lo = trade_api_category.to_ascii_lowercase();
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
        trade_api_category: trade_api_category.to_string(),
    }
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

/// Assembles the default checked mod list (including `pseudo_total_elemental_resistance`, capped at 5)
/// and default equipment filters (including extra corrupted `rune_sockets`) for an item's default price check.
pub fn build_default_price_check_selection(
    matched: &[Trade2MatchedMod],
    pseudos: &[Trade2MatchedMod],
    eq_defaults: &[Trade2EquipmentFilterDefault],
) -> (Vec<Trade2SelectedMod>, Option<Trade2EquipmentFilters>) {
    let mut selected: Vec<Trade2SelectedMod> = Vec::new();
    for m in pseudos.iter().chain(matched.iter()) {
        if !m.default_checked || selected.len() >= 5 {
            continue;
        }
        if m.bound_is_max {
            selected.push(Trade2SelectedMod {
                stat_id: m.stat_id.clone(),
                min: None,
                max: m.max_relaxed.or(m.max_exact),
            });
        } else {
            selected.push(Trade2SelectedMod {
                stat_id: m.stat_id.clone(),
                min: m.min_relaxed.or(m.min_exact),
                max: None,
            });
        }
    }

    let mut eq = Trade2EquipmentFilters::default();
    let mut has_eq = false;
    for d in eq_defaults {
        if !d.default_checked {
            continue;
        }
        if d.key == "rune_sockets" {
            eq.rune_sockets = Some(Trade2MinMax {
                min: Some(d.min_exact),
                max: None,
            });
            has_eq = true;
        }
    }

    (selected, has_eq.then_some(eq))
}

/// Builds an Exiled Exchange 2-style `type: "and"` price-check query & URL
/// for BOTH Rare/Magic items AND Unique items (`name` + `type`, no `nonunique` on Uniques, C3!),
/// with optional official PoE 2 `equipment_filters` (`dps`/`pdps`/`edps`/`aps`/`crit`/`ar`/`ev`/`es`/`block`/`rune_sockets`)!
pub fn build_rare_price_check_query(
    parsed: &PobParsedItemInfo,
    selected_mods: &[Trade2SelectedMod],
    equipment_filters: Option<&Trade2EquipmentFilters>,
    league: &str,
    include_base_type: bool,
) -> Trade2GeneratedQuery {
    build_rare_price_check_query_with_options(
        parsed,
        selected_mods,
        equipment_filters,
        league,
        include_base_type,
        &Trade2PriceCheckOptions::default(),
    )
}

/// Extended price-check query builder supporting `statusMode` (`"securable"` default vs `"available"`),
/// `misc_filters` (`corrupted`, `sanctified`, `ilvl`, `quality`), and `anyExplicit` rewriting of
/// `fractured.*`/`desecrated.*` stat IDs to `explicit.*` for broader finished-rare comps.
pub fn build_rare_price_check_query_with_options(
    parsed: &PobParsedItemInfo,
    selected_mods: &[Trade2SelectedMod],
    equipment_filters: Option<&Trade2EquipmentFilters>,
    league: &str,
    include_base_type: bool,
    opts: &Trade2PriceCheckOptions,
) -> Trade2GeneratedQuery {
    let catalog = Trade2StatCatalog::global();
    let trade_cat = item_type_to_trade_category(&parsed.item_type, &parsed.sub_type);
    let is_unique = parsed.rarity.eq_ignore_ascii_case("UNIQUE")
        || parsed.rarity.eq_ignore_ascii_case("RELIC");

    let mut filters = Map::new();
    let mut tf = Map::new();
    if !trade_cat.is_empty() && !is_unique {
        tf.insert("category".to_string(), json!({ "option": trade_cat }));
    }
    if is_unique {
        tf.insert("rarity".to_string(), json!({ "option": "unique" }));
    } else {
        tf.insert("rarity".to_string(), json!({ "option": "nonunique" }));
    }
    if !tf.is_empty() {
        filters.insert("type_filters".to_string(), json!({ "filters": tf }));
    }

    let mut eq_filter_count = 0usize;
    if let Some(eq) = equipment_filters {
        let eq_map = eq.to_filter_map();
        eq_filter_count = eq_map.len();
        if !eq_map.is_empty() {
            filters.insert(
                "equipment_filters".to_string(),
                json!({
                    "disabled": false,
                    "filters": Value::Object(eq_map)
                }),
            );
        }
    }

    let mut misc_map = Map::new();
    if let Some(corrupted) = opts.corrupted {
        misc_map.insert(
            "corrupted".to_string(),
            json!({ "option": if corrupted { "true" } else { "false" } }),
        );
    }
    if let Some(sanctified) = opts.sanctified {
        misc_map.insert(
            "sanctified".to_string(),
            json!({ "option": if sanctified { "true" } else { "false" } }),
        );
    }
    if let Some(ilvl_min) = opts.ilvl_min.filter(|&v| v > 0) {
        misc_map.insert("ilvl".to_string(), json!({ "min": ilvl_min }));
    }
    if let Some(quality_min) = opts.quality_min.filter(|&v| v > 0) {
        misc_map.insert("quality".to_string(), json!({ "min": quality_min }));
    }
    let misc_filter_count = misc_map.len();
    if !misc_map.is_empty() {
        filters.insert(
            "misc_filters".to_string(),
            json!({
                "disabled": false,
                "filters": Value::Object(misc_map)
            }),
        );
    }

    let any_explicit = opts.any_explicit.unwrap_or(false);
    let mut merged_mods: Vec<(String, Option<f64>, Option<f64>)> = Vec::new();
    let mut seen_idx: HashMap<String, usize> = HashMap::new();
    for m in selected_mods {
        let eff_stat_id = if any_explicit {
            if let Some(rest) = m
                .stat_id
                .strip_prefix("fractured.")
                .or_else(|| m.stat_id.strip_prefix("desecrated."))
            {
                let rewritten = format!("explicit.{rest}");
                if catalog.valid_ids.is_empty() || catalog.is_valid_stat_id(&rewritten) {
                    rewritten
                } else {
                    m.stat_id.clone()
                }
            } else {
                m.stat_id.clone()
            }
        } else {
            m.stat_id.clone()
        };
        if !catalog.valid_ids.is_empty() && !catalog.is_valid_stat_id(&eff_stat_id) {
            continue;
        }
        let add_min = m.min.filter(|v| v.is_finite());
        let add_max = m.max.filter(|v| v.is_finite());
        if let Some(&idx) = seen_idx.get(&eff_stat_id) {
            if let Some(mn) = add_min {
                let prev = merged_mods[idx].1.unwrap_or(0.0);
                merged_mods[idx].1 = Some(((prev + mn) * 100.0).round() / 100.0);
            }
            if let Some(mx) = add_max {
                let prev = merged_mods[idx].2.unwrap_or(0.0);
                merged_mods[idx].2 = Some(((prev + mx) * 100.0).round() / 100.0);
            }
            continue;
        }
        if merged_mods.len() >= 12 {
            continue;
        }
        seen_idx.insert(eff_stat_id.clone(), merged_mods.len());
        merged_mods.push((eff_stat_id, add_min, add_max));
    }

    let and_filters: Vec<Value> = merged_mods
        .into_iter()
        .map(|(eff_stat_id, min_opt, max_opt)| {
            let mut val_map = Map::new();
            if let Some(mn) = min_opt {
                val_map.insert("min".to_string(), json!(mn));
            }
            if let Some(mx) = max_opt {
                val_map.insert("max".to_string(), json!(mx));
            }
            json!({
                "id": eff_stat_id,
                "value": Value::Object(val_map)
            })
        })
        .collect();

    let status_opt = match opts
        .status_mode
        .as_deref()
        .map(str::trim)
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("available") => "available",
        Some("online") => "online",
        Some("onlineleague") => "onlineleague",
        Some("any") => "any",
        _ => "securable",
    };

    let mut query_body = Map::new();
    query_body.insert("status".to_string(), json!({ "option": status_opt }));
    if is_unique {
        let u_name = if !parsed.title.is_empty() {
            &parsed.title
        } else {
            &parsed.name
        };
        if !u_name.is_empty() {
            query_body.insert("name".to_string(), json!(u_name));
        }
        if !parsed.base_name.is_empty() {
            query_body.insert("type".to_string(), json!(parsed.base_name));
        }
    } else if include_base_type && !parsed.base_name.is_empty() {
        query_body.insert("type".to_string(), json!(parsed.base_name));
    }
    query_body.insert("filters".to_string(), Value::Object(filters));
    query_body.insert(
        "stats".to_string(),
        json!([{ "type": "and", "filters": and_filters }]),
    );

    let query_json = json!({
        "query": Value::Object(query_body),
        "sort": { "price": "asc" }
    });

    let url = format!(
        "https://www.pathofexile.com/trade2/search/poe2/{}?q={}",
        percent_encode(league),
        percent_encode(&query_json.to_string())
    );

    Trade2GeneratedQuery {
        url,
        query_json,
        filter_count: and_filters.len() + eq_filter_count + misc_filter_count,
        complexity_used: 8 + and_filters.len() * 4 + (eq_filter_count + misc_filter_count) * 3,
        trade_api_category: trade_cat.to_string(),
    }
}

/// Builds an official PoE 2 Trade 2 search URL for a specific Unique item sorted by price ascending.
pub fn build_unique_search_url(name: &str, base_name: &str, league: &str) -> String {
    let mut query_body = Map::new();
    query_body.insert("status".to_string(), json!({ "option": "securable" }));
    query_body.insert("name".to_string(), json!(name));
    if !base_name.is_empty() {
        query_body.insert("type".to_string(), json!(base_name));
    }
    query_body.insert("stats".to_string(), json!([{ "type": "and", "filters": [] }]));

    let payload = json!({
        "query": Value::Object(query_body),
        "sort": { "price": "asc" }
    });
    format!(
        "https://www.pathofexile.com/trade2/search/poe2/{}?q={}",
        percent_encode(league),
        percent_encode(&payload.to_string())
    )
}

fn mode_weights(mode: &str) -> (f64, f64, f64) {
    match mode.to_ascii_lowercase().as_str() {
        "dps" | "max_dps" => (1.8, 0.25, 0.15),
        "survival" | "ehp" => (0.25, 1.5, 1.2),
        _ => (1.0, 0.85, 0.55),
    }
}

/// Ranks every active gear slot by REAL PoB2 relative upgrade headroom (comparing realistic attainable rare rolls
/// vs currently equipped item in the SAME `% over blank` denominator with mode-matched weights, C1!),
/// with ZERO `ilvl` penalties, graceful per-slot error recovery (M5), and live Trade 2 Weighted Sum URLs!
pub fn compute_slot_priority_advisor(
    engine: &PoBEngineHandle,
    sheet: &PobCharacterSheet,
    league: &str,
    mode: &str,
    max_price: Option<u32>,
) -> Result<SlotPriorityAdvisorResult, String> {
    if !engine.status().ready {
        return Err("PoB2 engine is not ready".to_string());
    }
    let t0 = Instant::now();
    let mut core_slots = vec![
        "Weapon 1",
        "Weapon 2",
        "Helmet",
        "Body Armour",
        "Gloves",
        "Boots",
        "Amulet",
        "Ring 1",
        "Ring 2",
        "Belt",
    ];
    // Include Ring 3 dynamically if Unseen Hand is active on this character (L6)
    if sheet.equipped_slots.contains_key("Ring 3") {
        core_slots.push("Ring 3");
    }

    let query_opts = Trade2QueryOptions {
        max_level: Some(sheet.level),
        max_price,
        max_price_currency: None, // Exalted Orb Equivalent across all currencies (M4)
        status: Some("securable".to_string()),
        min_weight: None,
        non_unique_only: true,
        ..Default::default()
    };

    let (w_dps, w_ehp, w_max) = mode_weights(mode);

    let worst_type = sheet.metrics.worst_max_hit_type.clone();
    let worst_val = sheet.metrics.worst_max_hit;
    let worst_bottleneck = format!(
        "{} Max Hit {} (F{}/C{}/L{}/Ch{})",
        worst_type,
        worst_val,
        sheet.metrics.fire_res,
        sheet.metrics.cold_res,
        sheet.metrics.light_res,
        sheet.metrics.chaos_res
    );

    let mut entries: Vec<SlotPriorityEntry> = Vec::new();
    let mut last_err: Option<String> = None;

    for slot in core_slots {
        let w_res = match engine.compute_slot_weights(
            PobSlotWeightsRequest {
                slot_name: slot.to_string(),
                mode: mode.to_string(),
                item_category: None,
                max_mods: Some(36),
            },
            Duration::from_secs(20),
        ) {
            Ok(r) => r,
            Err(e) => {
                // Fail fast only if worker disconnected; otherwise gracefully skip timed-out/failed slot (M5)
                if e.contains("disconnected") || e.contains("shutting down") {
                    return Err(e);
                }
                last_err = Some(e);
                continue;
            }
        };

        if w_res.error.is_some() || w_res.weights.is_empty() {
            continue;
        }

        // Display-friendly current slot contribution (% lost if slot unequipped)
        let cur_dps_contrib = (-w_res.blank_delta_dps_pct).max(0.0);
        let cur_ehp_contrib = (-w_res.blank_delta_ehp_pct).max(0.0);

        // C1 fix: Symmetric `% over blank` comparison with exact mode weights!
        // `realistic_over_blank` sums the top 4 attainable midpoint rare rolls over blank base;
        // `current_over_blank` measures what the currently equipped item ALREADY provides over blank base.
        // Dividing `(realistic - current) / (100 + current)` gives the TRUE % upgrade over your live character!
        let realistic_over_blank: f64 = w_res
            .weights
            .iter()
            .take(4)
            .map(|w| w.total_gain_pct.max(0.0))
            .sum();
        let current_over_blank = (w_res.equipped_over_blank_dps_pct.max(0.0) * w_dps)
            + (w_res.equipped_over_blank_ehp_pct.max(0.0) * w_ehp)
            + (w_res.equipped_over_blank_max_hit_pct.max(0.0) * w_max);
        let raw_delta = (realistic_over_blank - current_over_blank).max(0.0);
        let relative_upgrade_pct = (raw_delta / (100.0 + current_over_blank.max(0.0))) * 100.0;
        let empty_bonus = if w_res.equipped_name == "(Empty)" {
            15.0
        } else {
            0.0
        };
        let headroom = relative_upgrade_pct + empty_bonus;

        let top_names: Vec<String> = w_res
            .weights
            .iter()
            .take(3)
            .map(|w| {
                let short = w
                    .text
                    .replace("#% increased ", "+%")
                    .replace("#% to ", "+%")
                    .replace("Adds # to # ", "+Flat ")
                    .replace("# to maximum ", "+");
                format!("{} ({:+.1}%)", short, w.total_gain_pct)
            })
            .collect();

        let reason = if w_res.equipped_name == "(Empty)" {
            format!("Empty slot — huge free stats: {}", top_names.join(", "))
        } else {
            format!(
                "Best rolls: {} (current slot adds +{:.1}% DPS / +{:.1}% eHP)",
                top_names.join(", "),
                cur_dps_contrib,
                cur_ehp_contrib
            )
        };

        let generated = build_weighted_upgrade_query(&w_res, league, &query_opts);
        entries.push(SlotPriorityEntry {
            rank: 0,
            slot_name: slot.to_string(),
            equipped_name: w_res.equipped_name,
            item_category: w_res.item_category,
            trade_api_category: w_res.trade_api_category,
            headroom_score: (headroom * 10.0).round() / 10.0,
            current_dps_contribution_pct: (cur_dps_contrib * 10.0).round() / 10.0,
            current_ehp_contribution_pct: (cur_ehp_contrib * 10.0).round() / 10.0,
            reason,
            top_mods: w_res.weights.into_iter().take(6).collect(),
            trade_url: generated.url,
            trade_query_json: generated.query_json,
        });
    }

    if entries.is_empty() {
        if let Some(err) = last_err {
            return Err(err);
        }
    }

    entries.sort_by(|a, b| {
        b.headroom_score
            .partial_cmp(&a.headroom_score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    for (idx, e) in entries.iter_mut().enumerate() {
        e.rank = idx + 1;
    }

    Ok(SlotPriorityAdvisorResult {
        mode: mode.to_string(),
        league: league.to_string(),
        worst_bottleneck,
        slots: entries,
        calc_ms: t0.elapsed().as_millis() as u64,
    })
}

/// Enriches PoB2-simulated Unique recommendations with live `poe2scout` prices and Trade 2 search URLs (M6).
pub fn enrich_unique_recommendations(
    sim: PobUniqueAdvisorResult,
    price_cache: &PriceCache,
    league: &str,
) -> EnrichedUniqueAdvisorResult {
    let div_rate = if price_cache.divine_price > 0.0 {
        price_cache.divine_price
    } else {
        300.0
    };
    let recs = sim
        .recommendations
        .into_iter()
        .map(|mut u| {
            let name_key = u.name.trim().to_lowercase();
            let full_key = format!("{} {}", u.name.trim(), u.base_name.trim()).to_lowercase();
            let rec_price = price_cache
                .by_name
                .get(&name_key)
                .or_else(|| price_cache.by_text.get(&name_key))
                .or_else(|| price_cache.by_name.get(&full_key))
                .or_else(|| price_cache.by_text.get(&full_key))
                .map(|r| r.current_price);
            let (price_exalted, price_divine, price_display, cost_ex, cost_div) = match rec_price {
                Some(ex) if ex.is_finite() && ex >= div_rate => {
                    let dv_disp = (ex / div_rate * 10.0).round() / 10.0;
                    let ex_r = (ex * 10.0).round() / 10.0;
                    let dv_exact = (ex / div_rate * 1000.0).round() / 1000.0;
                    (
                        Some(ex_r),
                        Some(dv_disp),
                        format!("{dv_disp:.1} div"),
                        Some(ex_r),
                        Some(dv_exact),
                    )
                }
                Some(ex) if ex.is_finite() && ex >= 1.0 => {
                    let ex_r = (ex * 100.0).round() / 100.0;
                    let dv_exact = (ex / div_rate * 1000.0).round() / 1000.0;
                    (
                        Some(ex.round()),
                        None,
                        format!("{:.0} ex", ex.round()),
                        Some(ex_r),
                        Some(dv_exact),
                    )
                }
                Some(ex) if ex.is_finite() && ex > 0.0 => {
                    let ex_r = (ex * 100.0).round() / 100.0;
                    let ex_disp = (ex * 10.0).round() / 10.0;
                    let dv_exact = (ex / div_rate * 1000.0).round() / 1000.0;
                    (
                        Some(ex_disp),
                        None,
                        format!("{ex_disp:.1} ex"),
                        Some(ex_r),
                        Some(dv_exact),
                    )
                }
                _ => (None, None, "Check Trade".to_string(), None, None),
            };
            let gain = if u.composite_score > 0.0 {
                u.composite_score
            } else {
                u.clear_dps_pct
            };
            u.cost_ex = cost_ex;
            u.cost_div = cost_div;
            u.gain_per_exalt = cost_ex
                .filter(|&ex| ex > 0.0 && gain > 0.0)
                .map(|ex| ((gain / ex.max(0.5)) * 100.0).round() / 100.0);
            // Keep base.trade_url None so EnrichedUniqueRecommendation.trade_url is the sole serialized `tradeUrl` key
            u.trade_url = None;
            let trade_url = build_unique_search_url(&u.name, &u.base_name, league);
            EnrichedUniqueRecommendation {
                base: u,
                price_exalted,
                price_divine,
                price_display,
                trade_url,
            }
        })
        .collect();

    EnrichedUniqueAdvisorResult {
        league: league.to_string(),
        evaluated_count: sim.evaluated_count,
        upgrade_count: sim.upgrade_count,
        recommendations: recs,
        calc_ms: sim.calc_ms,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pob_engine::live_sync::build_character_input_from_live;
    use crate::state::LiveState;

    #[test]
    fn gate4_regression_c2_c3_c4_m1_m2_m3_m4() {
        let catalog = Trade2StatCatalog::global();
        assert!(catalog.total_entries >= 9000);

        // C2 + M3: Placeholder-aligned scalar extraction & fixed-digit disambiguation!
        let tricky_item = PobParsedItemInfo {
            name: "Hand of Wisdom and Action".into(),
            title: "Hand of Wisdom and Action".into(),
            base_name: "Furtive Wraps".into(),
            rarity: "UNIQUE".into(),
            item_type: "Gloves".into(),
            sub_type: String::new(),
            item_level: 80,
            quality: 0,
            corrupted: false,
            sockets: 0,
            runes: Vec::new(),
            requirements: Default::default(),
            weapon: None,
            armour: None,
            mod_lines: vec![
                // Fixed-digit per-10 Dex vs per-20 Dex (C2 + M3)
                PobParsedModLine {
                    line: "3% increased Attack Speed per 20 Dexterity".into(),
                    category: "explicit".into(),
                    parsed: true,
                    ..Default::default()
                },
                // `# to #` + trailing `per 20 Intelligence` (C2)
                PobParsedModLine {
                    line: "Adds 1 to 10 Lightning Damage to Attacks per 20 Intelligence".into(),
                    category: "explicit".into(),
                    parsed: true,
                    ..Default::default()
                },
                // Zero-placeholder stat with embedded number 60 (C2: must return value = None!)
                PobParsedModLine {
                    line: "When you kill a Rare monster, you gain its Modifiers for 60 seconds".into(),
                    category: "explicit".into(),
                    parsed: true,
                    ..Default::default()
                },
                // Inverse `reduced` stat -> matches `increased` with negated `max` bound (C4!)
                PobParsedModLine {
                    line: "20% reduced Attribute Requirements".into(),
                    category: "explicit".into(),
                    parsed: true,
                    ..Default::default()
                },
                // Plural Charm Slots (C4!)
                PobParsedModLine {
                    line: "Has 2 Charm Slots".into(),
                    category: "implicit".into(),
                    parsed: true,
                    ..Default::default()
                },
                // Singular "an additional Arrow" (C4!)
                PobParsedModLine {
                    line: "Bow Attacks fire an additional Arrow".into(),
                    category: "explicit".into(),
                    parsed: true,
                    ..Default::default()
                },
                // Negative resist relaxation (C4: -10% -> relaxed -12%, not -10%!)
                PobParsedModLine {
                    line: "-10% to all Elemental Resistances".into(),
                    category: "explicit".into(),
                    parsed: true,
                    ..Default::default()
                },
            ],
            ..Default::default()
        };

        let matched = match_item_mods_to_trade2(&tricky_item);
        for m in &matched {
            println!("  Gate4 matched: id={} text='{}' val={:?} inv={} min={:?}/{:?} max={:?}/{:?}", m.stat_id, m.trade_text, m.value, m.inverted, m.min_exact, m.min_relaxed, m.max_exact, m.max_relaxed);
        }

        // Verify per-20 Dex picked `per 20 Dexterity` (NOT per 10!) with value 3.0 (NOT (3+20)/2=11.5!)
        let dex_mod = matched.iter().find(|m| m.raw_line.contains("per 20 Dexterity")).expect("per 20 Dexterity must match");
        assert!(dex_mod.trade_text.contains("per 20 Dexterity"), "M3: must disambiguate per 20 vs per 10 Dexterity (got {})", dex_mod.trade_text);
        assert_eq!(dex_mod.value, Some(3.0), "C2: scalar must be 3.0, not average of 3 and 20!");

        // Verify `# to # ... per 20 Intelligence` gets midpoint (1+10)/2 = 5.5!
        let int_mod = matched.iter().find(|m| m.raw_line.contains("per 20 Intelligence")).expect("per 20 Int must match");
        assert_eq!(int_mod.value, Some(5.5), "C2: midpoint of 1 to 10 must be 5.5!");

        // Verify zero-placeholder Headhunter line has value == None!
        let hh_mod = matched.iter().find(|m| m.raw_line.contains("60 seconds")).expect("Headhunter mod must match");
        assert_eq!(hh_mod.value, None, "C2: 0-placeholder stat must NOT extract bogus value 60!");

        // Verify inverse `20% reduced Attribute Requirements` -> inverted=true, bound_is_max=true, max_exact=-20, max_relaxed=-17!
        let inv_mod = matched.iter().find(|m| m.raw_line.contains("Attribute Requirements")).expect("C4: reduced Attribute Requirements must match via antonym swap");
        assert!(inv_mod.inverted && inv_mod.bound_is_max);
        assert_eq!(inv_mod.max_exact, Some(-20.0));
        assert_eq!(inv_mod.max_relaxed, Some(-17.0));

        // Verify plural `Has 2 Charm Slots` and singular `an additional Arrow`!
        let charm_mod = matched.iter().find(|m| m.raw_line.contains("Charm Slots")).expect("C4: Has 2 Charm Slots must match");
        assert_eq!(charm_mod.value, Some(2.0));
        let arrow_mod = matched.iter().find(|m| m.raw_line.contains("an additional Arrow")).expect("C4: an additional Arrow must match");
        assert_eq!(arrow_mod.value, Some(1.0));

        // Verify negative resist relaxation (-10 -> -12)!
        let neg_res = matched.iter().find(|m| m.raw_line.contains("-10%")).expect("-10% all res must match");
        assert_eq!(neg_res.min_exact, Some(-10.0));
        assert_eq!(neg_res.min_relaxed, Some(-12.0));

        // C3: Unique item price-check query MUST include `name` + `type` and `rarity: unique` (NOT `nonunique`!)
        let uq = build_rare_price_check_query(&tricky_item, &[], None, "Conquerors of Wraeclast", false);
        assert_eq!(uq.query_json["query"]["name"], json!("Hand of Wisdom and Action"));
        assert_eq!(uq.query_json["query"]["type"], json!("Furtive Wraps"));
        assert_eq!(uq.query_json["query"]["filters"]["type_filters"]["filters"]["rarity"]["option"], json!("unique"));

        // M2: Unlabeled local weapon Crit (`stat_2375316951`) vs global Crit (`stat_587431675`)!
        let crit_weapon = PobParsedItemInfo {
            name: "Crit Xbow".into(),
            title: "Crit Xbow".into(),
            base_name: "Bombard Crossbow".into(),
            rarity: "RARE".into(),
            item_type: "Crossbow".into(),
            item_level: 75,
            weapon: Some(PobParsedWeaponInfo {
                total_dps: 400.0,
                phys_dps: 400.0,
                ele_dps: 0.0,
                chaos_dps: 0.0,
                attack_rate: 1.6,
                crit_chance: 6.5,
            }),
            mod_lines: vec![PobParsedModLine {
                line: "25% increased Critical Hit Chance".into(),
                category: "explicit".into(),
                parsed: true,
                ..Default::default()
            }],
            ..Default::default()
        };
        let cw_matched = match_item_mods_to_trade2(&crit_weapon);
        assert_eq!(
            cw_matched[0].stat_id, "explicit.stat_2375316951",
            "M2: Weapon Critical Hit Chance must match local stat_2375316951!"
        );

        // Pass 2: Equipment filter defaults + Pseudo stat combiners + equipment_filters JSON emission!
        let eq_defs = build_equipment_filter_defaults(&crit_weapon);
        assert!(eq_defs.iter().any(|d| d.key == "dps" && d.min_exact == 400.0 && d.min_relaxed == 340.0));
        assert!(eq_defs.iter().any(|d| d.key == "aps" && (d.value - 1.6).abs() < 0.01));
        assert!(eq_defs.iter().any(|d| d.key == "crit" && (d.value - 6.5).abs() < 0.01));

        let eq_filters = Trade2EquipmentFilters {
            dps: Some(Trade2MinMax { min: Some(340.0), max: None }),
            aps: Some(Trade2MinMax { min: Some(1.4), max: None }),
            ..Default::default()
        };
        let eq_q = build_rare_price_check_query(&crit_weapon, &[], Some(&eq_filters), "Conquerors of Wraeclast", false);
        assert_eq!(eq_q.query_json["query"]["filters"]["equipment_filters"]["filters"]["dps"]["min"], json!(340.0));
        assert_eq!(eq_q.query_json["query"]["filters"]["equipment_filters"]["filters"]["aps"]["min"], json!(1.4));
        assert_eq!(eq_q.filter_count, 2);

        let pseudo_ring = PobParsedItemInfo {
            name: "Tri-Res Band".into(),
            title: "Tri-Res Band".into(),
            base_name: "Prismatic Ring".into(),
            rarity: "RARE".into(),
            item_type: "Ring".into(),
            item_level: 72,
            mod_lines: vec![
                PobParsedModLine { line: "+10% to all Elemental Resistances".into(), category: "implicit".into(), parsed: true, ..Default::default() },
                PobParsedModLine { line: "+32% to Fire Resistance".into(), category: "explicit".into(), parsed: true, ..Default::default() },
                PobParsedModLine { line: "+28% to Cold and Lightning Resistances".into(), category: "explicit".into(), parsed: true, ..Default::default() },
                PobParsedModLine { line: "+19% to Chaos Resistance".into(), category: "explicit".into(), parsed: true, ..Default::default() },
                PobParsedModLine { line: "+65 to maximum Life".into(), category: "explicit".into(), parsed: true, ..Default::default() },
                PobParsedModLine { line: "+25 to Strength".into(), category: "explicit".into(), parsed: true, ..Default::default() },
                PobParsedModLine { line: "+20 to Dexterity".into(), category: "explicit".into(), parsed: true, ..Default::default() },
                // Rune line must NOT inflate pseudo totals!
                PobParsedModLine { line: "+12% to Fire Resistance".into(), category: "rune".into(), parsed: true, ..Default::default() },
            ],
            ..Default::default()
        };
        let pseudos = build_pseudo_mods_for_item(&pseudo_ring);
        let p_ele = pseudos.iter().find(|p| p.stat_id == "pseudo.pseudo_total_elemental_resistance").expect("pseudo ele res");
        // 10*3 + 32 + 28*2 = 118%
        assert_eq!(p_ele.value, Some(118.0));
        let p_res = pseudos.iter().find(|p| p.stat_id == "pseudo.pseudo_total_resistance").expect("pseudo total res");
        assert_eq!(p_res.value, Some(137.0));
        let p_life = pseudos.iter().find(|p| p.stat_id == "pseudo.pseudo_total_life").expect("pseudo total life");
        // 65 + 25*2 = 115
        assert_eq!(p_life.value, Some(115.0));
        let p_attr = pseudos.iter().find(|p| p.stat_id == "pseudo.pseudo_total_attributes").expect("pseudo total attrs");
        assert_eq!(p_attr.value, Some(45.0));
    }

    #[test]
    fn pass4_trade2_catalog_mod_matcher_and_overcap_zero_weight_validation() {
        let catalog = Trade2StatCatalog::global();
        assert!(catalog.total_entries >= 9000);

        let handle = PoBEngineHandle::spawn(None);
        handle
            .wait_until_ready(Duration::from_secs(30))
            .expect("PoB2 engine must boot");

        // 1. Overcap Fire Res (75%+30 overcap) -> 0 weight; Uncapped Cold (-60%) -> HIGH weight;
        //    AND mirror-tier Crossbow vs Empty Ring 1 -> Empty Ring MUST beat mirror Crossbow (C1 fix!)!
        let mut live = LiveState::default();
        live.character.name = "MirrorXbowTester".into();
        live.character.class = "Gemling Legionnaire".into();
        live.character.level = 70;
        live.location.area_code = "Map_T5".into();
        live.location.area_level = Some(70);
        live.achievements_seen = vec!["FRAct6Complete".into()];
        live.custom_skills = Some(vec![PobSkillGroupInput {
            label: "Rapid Shot".into(),
            role: "clear".into(),
            enabled: true,
            include_in_full_dps: true,
            weapon_set: 0,
            gems: vec![PobGemInput {
                name: "Rapid Shot".into(),
                game_id: None,
                level: 17,
                quality: 0,
                enabled: true,
                count: 1,
                ..Default::default()
            }],
        }]);
        live.equipped_gear.insert(
            "Weapon".into(),
            json!({ "raw": "Item Class: Crossbows\nRarity: Rare\nMirror Doom\nBombard Crossbow\n--------\nItem Level: 84\n--------\n40% increased Physical Damage (rune)\n--------\n179% increased Physical Damage\nAdds 45 to 90 Physical Damage\nAdds 30 to 120 Lightning Damage\n25% increased Attack Speed\n+6 to Level of all Projectile Skills" }),
        );
        live.equipped_gear.insert(
            "BodyArmour".into(),
            json!({ "raw": "Item Class: Body Armours\nRarity: Rare\nFire Wall\nWaxed Jacket\n--------\nItem Level: 70\n--------\n+90 to maximum Life\n+45% to Fire Resistance\n+45% to Lightning Resistance" }),
        );
        live.equipped_gear.insert(
            "Helmet".into(),
            json!({ "raw": "Item Class: Helmets\nRarity: Rare\nFire Crown\nHooded Mask\n--------\nItem Level: 70\n--------\n+80 to maximum Life\n+45% to Fire Resistance\n+45% to Lightning Resistance" }),
        );
        live.equipped_gear.insert(
            "Boots".into(),
            json!({ "raw": "Item Class: Boots\nRarity: Rare\nFire Steps\nEmbossed Boots\n--------\nItem Level: 70\n--------\n25% increased Movement Speed\n+45% to Fire Resistance\n+45% to Lightning Resistance" }),
        );
        live.equipped_gear.insert(
            "Belt".into(),
            json!({ "raw": "Item Class: Belts\nRarity: Rare\nFire Sash\nLinen Belt\n--------\nItem Level: 70\n--------\n+70 to maximum Life\n+45% to Fire Resistance\n+30% to Lightning Resistance" }),
        );

        let input = build_character_input_from_live(&live, None, None);
        let sheet = handle
            .sync_character(input, true, Duration::from_secs(15))
            .expect("sync must succeed");
        assert_eq!(sheet.metrics.fire_res, 75);
        assert!(sheet.metrics.fire_res_over_cap >= 30);
        assert_eq!(sheet.metrics.cold_res, -60);

        let ring_w = handle
            .compute_slot_weights(
                PobSlotWeightsRequest {
                    slot_name: "Ring 1".to_string(),
                    mode: "survival".to_string(),
                    item_category: None,
                    max_mods: Some(60),
                },
                Duration::from_secs(20),
            )
            .expect("Ring 1 survival weights must succeed");

        assert!(
            ring_w
                .weights
                .iter()
                .any(|w| w.stat_id == "explicit.stat_4220027924" && w.total_gain_pct > 20.0),
            "Uncapped -60% Cold Res MUST have high weight"
        );
        assert!(
            !ring_w.weights.iter().any(|w| w.stat_id == "explicit.stat_3372524247"),
            "Overcapped Fire Res MUST have 0 weight"
        );

        // Verify M4: Exalted Equivalent omits "option" when max_price_currency is None!
        let w_query = build_weighted_upgrade_query(
            &ring_w,
            "Conquerors of Wraeclast",
            &Trade2QueryOptions {
                max_level: Some(70),
                max_price: Some(50),
                max_price_currency: None,
                status: Some("securable".into()),
                min_weight: None,
                non_unique_only: true,
                ..Default::default()
            },
        );
        assert!(w_query.complexity_used <= 200);
        assert_eq!(w_query.query_json["sort"]["statgroup.0"], json!("desc"));
        assert!(
            w_query.query_json["query"]["filters"]["trade_filters"]["filters"]["price"]
                .get("option")
                .is_none(),
            "M4: max_price_currency: None must omit option for Exalted Orb Equivalent!"
        );

        // C1 verification: With a mirror-tier Crossbow and EMPTY Ring 1/2/Gloves/Amulet,
        // Weapon 1 MUST NOT steal #1 priority over empty slots!
        let advisor = compute_slot_priority_advisor(
            &handle,
            &sheet,
            "Conquerors of Wraeclast",
            "balanced",
            Some(50),
        )
        .expect("slot priority advisor must succeed");
        println!(
            "C1 Mirror Crossbow vs Empty Slots Advisor ({} ms): {:?}",
            advisor.calc_ms,
            advisor
                .slots
                .iter()
                .map(|s| (s.rank, &s.slot_name, s.headroom_score, &s.equipped_name))
                .collect::<Vec<_>>()
        );
        assert_ne!(
            advisor.slots[0].slot_name, "Weapon 1",
            "C1: Mirror-tier Crossbow MUST NOT rank #1 ahead of empty Ring/Gloves/Amulet slots!"
        );

        // C6 verification: Bow with EMPTY Weapon 2 MUST probe Quiver (NOT falsely report Weapon 2 blocked!)
        let mut bow_live = live.clone();
        bow_live.equipped_gear.insert(
            "Weapon".into(),
            json!({ "raw": "Item Class: Bows\nRarity: Rare\nWind Bow\nShortbow\n--------\nItem Level: 70\n--------\n100% increased Physical Damage" }),
        );
        let bow_input = build_character_input_from_live(&bow_live, None, None);
        handle
            .sync_character(bow_input, true, Duration::from_secs(15))
            .expect("Bow sync must succeed");
        let quiver_w = handle
            .compute_slot_weights(
                PobSlotWeightsRequest {
                    slot_name: "Weapon 2".to_string(),
                    mode: "balanced".to_string(),
                    item_category: None,
                    max_mods: Some(25),
                },
                Duration::from_secs(20),
            )
            .expect("C6: Empty Weapon 2 on Bow build must probe Quiver cleanly!");
        println!(
            "C6 Bow Empty Weapon 2 probe: cat={} api={} tested={} weights={} err={:?}",
            quiver_w.item_category,
            quiver_w.trade_api_category,
            quiver_w.tested_mods,
            quiver_w.weights.len(),
            quiver_w.error
        );
        assert!(quiver_w.error.is_none());
        assert_eq!(quiver_w.item_category, "Quiver");
        assert_eq!(quiver_w.trade_api_category, "armour.quiver");

        handle.shutdown();
    }

    #[test]
    fn v708_more_spell_damage_slot_disambiguation_and_dead_mod_guard() {
        let catalog = Trade2StatCatalog::global();
        assert!(catalog.total_entries >= 9000);

        let mk_caster = |item_type: &str, base: &str, mods: Vec<(&str, &str, bool, bool, bool)>| PobParsedItemInfo {
            name: format!("Test {item_type}"),
            title: format!("Test {item_type}"),
            base_name: base.into(),
            rarity: "RARE".into(),
            item_type: item_type.into(),
            item_level: 78,
            mod_lines: mods
                .into_iter()
                .map(|(line, cat, frac, craft, desc)| PobParsedModLine {
                    line: line.into(),
                    category: cat.into(),
                    fractured: frac,
                    crafted: craft,
                    desecrated: desc,
                    parsed: true,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        };

        // 1. Wand -> explicit.stat_586295982 (NOT Staff stat_2886964002!)
        let wand = mk_caster(
            "Wand",
            "Attuned Wand",
            vec![
                ("48% more Spell Damage", "explicit", false, false, false),
                ("Gain 24% of Damage as Extra Cold Damage", "explicit", false, false, false),
                ("+3 to Level of all Cold Spell Skills", "explicit", false, false, false),
                ("22% increased Cast Speed", "explicit", false, false, false),
            ],
        );
        let wm = match_item_mods_to_trade2(&wand);
        let wand_more = wm
            .iter()
            .find(|m| m.raw_line == "48% more Spell Damage")
            .expect("Wand more Spell Damage must match");
        assert_eq!(
            wand_more.stat_id, "explicit.stat_586295982",
            "Wand must map #% more Spell Damage to stat_586295982!"
        );
        assert_eq!(wand_more.value, Some(48.0));
        assert!(wand_more.default_checked, "#% more Spell Damage must default-check!");
        let wand_extra = wm
            .iter()
            .find(|m| m.raw_line.contains("as Extra Cold Damage"))
            .expect("Gain as Extra Cold must match");
        assert!(wand_extra.default_checked, "Gain as Extra Damage must default-check!");

        // Fractured & Desecrated variants on Wand also resolve to stat_586295982
        let wand_frac = mk_caster(
            "Wand",
            "Attuned Wand",
            vec![
                ("48% more Spell Damage", "explicit", true, false, false),
                ("24% more Spell Damage", "explicit", false, false, true),
            ],
        );
        let wfm = match_item_mods_to_trade2(&wand_frac);
        assert_eq!(wfm[0].stat_id, "fractured.stat_586295982");
        assert_eq!(wfm[1].stat_id, "desecrated.stat_586295982");

        // 2. Staff -> explicit.stat_2886964002 (and fractured.stat_2886964002)
        let staff = mk_caster(
            "Staff",
            "Chiming Staff",
            vec![
                ("82% more Spell Damage", "explicit", false, false, false),
                ("35% more Spell Damage", "explicit", true, false, false),
            ],
        );
        let sm = match_item_mods_to_trade2(&staff);
        assert_eq!(
            sm[0].stat_id, "explicit.stat_2886964002",
            "Staff must map #% more Spell Damage to stat_2886964002!"
        );
        assert_eq!(sm[0].value, Some(82.0));
        assert!(sm[0].default_checked);
        assert_eq!(sm[1].stat_id, "fractured.stat_2886964002");

        // 3. Focus -> explicit.stat_3217704906 (and crafted.stat_3217704906)
        let focus = mk_caster(
            "Focus",
            "Attuned Focus",
            vec![
                ("18% more Spell Damage", "explicit", false, false, false),
                ("15% more Spell Damage", "explicit", false, true, false),
                ("+1 to Level of all Spell Skills", "explicit", false, false, false),
            ],
        );
        let fm = match_item_mods_to_trade2(&focus);
        assert_eq!(
            fm[0].stat_id, "explicit.stat_3217704906",
            "Focus must map #% more Spell Damage to stat_3217704906!"
        );
        assert_eq!(fm[0].value, Some(18.0));
        assert!(fm[0].default_checked);
        assert_eq!(fm[1].stat_id, "crafted.stat_3217704906");

        // 4. Dead 1.0 mod & cross-slot guard in weighted + public count queries
        assert!(is_invalid_1_0_explicit_mod_for_category("weapon.wand", "explicit.stat_2974417149"));
        assert!(is_invalid_1_0_explicit_mod_for_category("weapon.wand", "explicit.stat_2886964002"));
        assert!(is_invalid_1_0_explicit_mod_for_category("weapon.wand", "explicit.stat_3217704906"));
        assert!(!is_invalid_1_0_explicit_mod_for_category("weapon.wand", "explicit.stat_586295982"));
        assert!(!is_invalid_1_0_explicit_mod_for_category("weapon.wand", "rune.stat_2974417149"));
        assert!(!is_invalid_1_0_explicit_mod_for_category("weapon.wand", "enchant.stat_2974417149"));
        assert!(is_invalid_1_0_explicit_mod_for_category("accessory.ring", "explicit.stat_3489782002"));
        assert!(!is_invalid_1_0_explicit_mod_for_category("accessory.amulet", "explicit.stat_3489782002"));

        let mk_w = |id: &str, text: &str, gain: f64| PobStatWeight {
            stat_id: id.into(),
            text: text.into(),
            test_val: 30.0,
            total_gain_pct: gain,
            weight_per_point: gain / 3.0,
            dps_pct: gain,
            ehp_pct: 0.0,
            worst_max_hit_pct: 0.0,
        };
        let dirty_wand_weights = PobSlotWeightsResult {
            slot_name: "Weapon 1".into(),
            item_category: "Wand".into(),
            trade_api_category: "weapon.wand".into(),
            mode: "dps".into(),
            tested_mods: 5,
            equipped_name: "Test Wand".into(),
            blank_delta_dps_pct: -20.0,
            blank_delta_ehp_pct: 0.0,
            equipped_over_blank_dps_pct: 25.0,
            equipped_over_blank_ehp_pct: 0.0,
            equipped_over_blank_max_hit_pct: 0.0,
            weights: vec![
                mk_w("explicit.stat_2974417149", "#% increased Spell Damage", 45.0),
                mk_w("explicit.stat_2886964002", "#% more Spell Damage", 40.0),
                mk_w("explicit.stat_3217704906", "#% more Spell Damage", 35.0),
                mk_w("explicit.stat_586295982", "#% more Spell Damage", 30.0),
                mk_w("explicit.stat_2891184298", "#% increased Cast Speed", 20.0),
            ],
            calc_ms: 10,
            cached: false,
            error: None,
        };
        let opts = Trade2QueryOptions::default();
        let pub_q = build_public_market_upgrade_query(&dirty_wand_weights, "Conquerors of Wraeclast", &opts);
        let pub_ids: Vec<&str> = pub_q.query_json["query"]["stats"][0]["filters"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|f| f["id"].as_str())
            .collect();
        assert_eq!(pub_ids, vec!["explicit.stat_586295982", "explicit.stat_2891184298"]);
        let w_q = build_weighted_upgrade_query(&dirty_wand_weights, "Conquerors of Wraeclast", &opts);
        let w_ids: Vec<&str> = w_q.query_json["query"]["stats"][0]["filters"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|f| f["id"].as_str())
            .collect();
        assert_eq!(w_ids, vec!["explicit.stat_586295982", "explicit.stat_2891184298"]);
    }

    #[test]
    fn v708_live_pob2_caster_wand_staff_focus_ring_1_0_weights() {
        let handle = PoBEngineHandle::spawn(None);
        handle
            .wait_until_ready(Duration::from_secs(30))
            .expect("PoB2 engine must boot");

        let mut live = LiveState::default();
        live.character.name = "FrostMage10Tester".into();
        live.character.class = "Stormweaver".into();
        live.character.level = 65;
        live.location.area_code = "Map_T1".into();
        live.location.area_level = Some(65);
        live.achievements_seen = vec!["FRAct6Complete".into()];
        live.custom_skills = Some(vec![PobSkillGroupInput {
            label: "Spark".into(),
            role: "clear".into(),
            enabled: true,
            include_in_full_dps: true,
            weapon_set: 0,
            gems: vec![PobGemInput {
                name: "Spark".into(),
                game_id: None,
                level: 16,
                quality: 0,
                enabled: true,
                count: 1,
                ..Default::default()
            }],
        }]);
        live.equipped_gear.insert(
            "Weapon".into(),
            json!({ "raw": "Item Class: Wands\nRarity: Rare\nStarter Twig\nAttuned Wand\n--------\nItem Level: 50\n--------\n25% more Spell Damage\n10% increased Cast Speed" }),
        );
        live.equipped_gear.insert(
            "Weapon2".into(),
            json!({ "raw": "Item Class: Foci\nRarity: Rare\nStarter Focus\nTwig Focus\n--------\nItem Level: 50\n--------\n12% more Spell Damage\n+15% to Fire Resistance" }),
        );

        let input = build_character_input_from_live(&live, None, None);
        handle
            .sync_character(input, true, Duration::from_secs(15))
            .expect("Caster sync must succeed");

        // 1. Wand (max_mods=36 like Slot Priority Advisor!) MUST include stat_586295982 and ZERO dead/cross-slot mods
        let wand_w = handle
            .compute_slot_weights(
                PobSlotWeightsRequest {
                    slot_name: "Weapon 1".into(),
                    mode: "dps".into(),
                    item_category: None,
                    max_mods: Some(36),
                },
                Duration::from_secs(20),
            )
            .expect("Wand weights must succeed");
        assert!(wand_w.error.is_none());
        assert_eq!(wand_w.trade_api_category, "weapon.wand");
        assert!(
            wand_w.weights.iter().any(|w| w.stat_id == "explicit.stat_586295982" && w.total_gain_pct > 5.0),
            "Wand MUST test & rank explicit.stat_586295982 (#% more Spell Damage), got: {:?}",
            wand_w.weights.iter().take(10).map(|w| (&w.stat_id, &w.text, w.total_gain_pct)).collect::<Vec<_>>()
        );
        for forbidden in [
            "explicit.stat_2974417149", // legacy % increased Spell Damage (weight=0)
            "explicit.stat_2886964002", // Staff more Spell Damage
            "explicit.stat_3217704906", // Focus more Spell Damage
            "explicit.stat_3141070085", // Bloodmarked % increased Elemental Damage
        ] {
            assert!(
                !wand_w.weights.iter().any(|w| w.stat_id == forbidden),
                "Wand weights must NOT contain dead/non-natural/cross-slot {forbidden}"
            );
        }

        // 2. Staff override (max_mods=36) MUST include stat_2886964002 and ZERO dead/cross-slot mods
        let staff_w = handle
            .compute_slot_weights(
                PobSlotWeightsRequest {
                    slot_name: "Weapon 1".into(),
                    mode: "dps".into(),
                    item_category: Some("Staff".into()),
                    max_mods: Some(36),
                },
                Duration::from_secs(20),
            )
            .expect("Staff weights must succeed");
        assert!(staff_w.error.is_none());
        assert_eq!(staff_w.trade_api_category, "weapon.staff");
        assert!(
            staff_w.weights.iter().any(|w| w.stat_id == "explicit.stat_2886964002" && w.total_gain_pct > 5.0),
            "Staff MUST test & rank explicit.stat_2886964002 (#% more Spell Damage), got: {:?}",
            staff_w.weights.iter().take(10).map(|w| (&w.stat_id, &w.text, w.total_gain_pct)).collect::<Vec<_>>()
        );
        for forbidden in [
            "explicit.stat_2974417149",
            "explicit.stat_586295982",
            "explicit.stat_3217704906",
            "explicit.stat_2473828449",
        ] {
            assert!(
                !staff_w.weights.iter().any(|w| w.stat_id == forbidden),
                "Staff weights must NOT contain dead/non-natural/cross-slot {forbidden}"
            );
        }

        // 3. Focus (max_mods=36) MUST include stat_3217704906 AND cap +Spell Skills test_val at +1 (natural cap!)
        let focus_w = handle
            .compute_slot_weights(
                PobSlotWeightsRequest {
                    slot_name: "Weapon 2".into(),
                    mode: "dps".into(),
                    item_category: None,
                    max_mods: Some(36),
                },
                Duration::from_secs(20),
            )
            .expect("Focus weights must succeed");
        assert!(focus_w.error.is_none());
        assert_eq!(focus_w.trade_api_category, "armour.focus");
        assert!(
            focus_w.weights.iter().any(|w| w.stat_id == "explicit.stat_3217704906" && w.total_gain_pct > 3.0),
            "Focus MUST test & rank explicit.stat_3217704906 (#% more Spell Damage), got: {:?}",
            focus_w.weights.iter().take(10).map(|w| (&w.stat_id, &w.text, w.total_gain_pct)).collect::<Vec<_>>()
        );
        if let Some(spell_lvl) = focus_w.weights.iter().find(|w| w.stat_id == "explicit.stat_124131830") {
            assert!(
                spell_lvl.test_val <= 1.0,
                "Focus natural +Spell Skills must cap at +1 (not Essence-only +2!), got test_val={}",
                spell_lvl.test_val
            );
        }
        for forbidden in [
            "explicit.stat_2974417149",
            "explicit.stat_2886964002",
            "explicit.stat_586295982",
        ] {
            assert!(
                !focus_w.weights.iter().any(|w| w.stat_id == forbidden),
                "Focus weights must NOT contain dead/cross-slot {forbidden}"
            );
        }

        // 4. Ring (max_mods=36) MUST NOT include dead flat ES (3489782002) or GenesisTree-only +1 Spell (124131830) / % Spell Dmg (2974417149)
        let ring_w = handle
            .compute_slot_weights(
                PobSlotWeightsRequest {
                    slot_name: "Ring 1".into(),
                    mode: "dps".into(),
                    item_category: None,
                    max_mods: Some(36),
                },
                Duration::from_secs(20),
            )
            .expect("Ring weights must succeed");
        assert!(ring_w.error.is_none());
        for forbidden in [
            "explicit.stat_3489782002", // dead flat ES on Ring
            "explicit.stat_124131830",  // GenesisTree-only +1 Spell on Ring
            "explicit.stat_2974417149", // GenesisTree-only % increased Spell Damage on Ring
        ] {
            assert!(
                !ring_w.weights.iter().any(|w| w.stat_id == forbidden),
                "Ring weights must NOT contain dead/GenesisTree-only {forbidden}"
            );
        }
        assert!(
            ring_w.weights.iter().any(|w| w.stat_id == "explicit.stat_2891184298"),
            "Ring DPS weights for caster must include natural Cast Speed (stat_2891184298)"
        );

        handle.shutdown();
    }

    #[test]
    fn v709_exhaustive_1_0_trade2_craft_gems_and_passives_regressions() {
        let catalog = Trade2StatCatalog::global();
        assert!(catalog.total_entries >= 9000);

        let mk_item = |item_type: &str, base: &str, has_armour: bool, mods: Vec<(&str, &str, bool)>| PobParsedItemInfo {
            name: format!("Test {item_type}"),
            title: format!("Test {item_type}"),
            base_name: base.into(),
            rarity: "RARE".into(),
            item_type: item_type.into(),
            item_level: 82,
            armour: if has_armour {
                Some(PobParsedArmourInfo {
                    armour: 0,
                    evasion: 0,
                    energy_shield: 120,
                    ward: 0,
                    block_chance: 0.0,
                })
            } else {
                None
            },
            mod_lines: mods
                .into_iter()
                .map(|(line, cat, desc)| PobParsedModLine {
                    line: line.into(),
                    category: cat.into(),
                    desecrated: desc,
                    parsed: true,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        };

        // 1. Runic Ward: Rare Verisium Armour & Amulet use explicit.stat_3336230913 (AlloyMaximumRunicWard);
        //    Unique Armour uses explicit.stat_774059442; Runes use rune.stat_774059442.
        let ward_chest = mk_item("Body Armour", "Waxed Jacket", true, vec![("+120 to maximum Runic Ward", "explicit", false)]);
        let mut ward_unique_chest = ward_chest.clone();
        ward_unique_chest.rarity = "UNIQUE".into();
        let ward_amu = mk_item("Amulet", "Lunar Amulet", false, vec![("+42 to maximum Runic Ward", "explicit", false)]);
        assert_eq!(match_item_mods_to_trade2(&ward_chest)[0].stat_id, "explicit.stat_3336230913");
        assert_eq!(match_item_mods_to_trade2(&ward_unique_chest)[0].stat_id, "explicit.stat_774059442");
        assert_eq!(match_item_mods_to_trade2(&ward_amu)[0].stat_id, "explicit.stat_3336230913");

        // 2. #% more Spell Fire Damage: Wand (1727490735) vs Staff (2819922232)
        let fire_wand = mk_item("Wand", "Attuned Wand", false, vec![("54% more Spell Fire Damage", "explicit", false)]);
        let fire_staff = mk_item("Staff", "Chiming Staff", false, vec![("58% more Spell Fire Damage", "explicit", false)]);
        assert_eq!(match_item_mods_to_trade2(&fire_wand)[0].stat_id, "explicit.stat_1727490735");
        assert_eq!(match_item_mods_to_trade2(&fire_staff)[0].stat_id, "explicit.stat_2819922232");

        // 3. Crossbow T1/T2/T3 plural explicit mods & Desecrated/Rune plurals
        let xbow = mk_item(
            "Crossbow",
            "Intricate Crossbow",
            false,
            vec![
                ("Loads 2 additional bolts", "explicit", false),
                ("Grenade Skills have +2 Cooldown Uses", "explicit", false),
            ],
        );
        let xm = match_item_mods_to_trade2(&xbow);
        assert_eq!(xm.len(), 2, "Both Crossbow plural mods must match: {:?}", xm);
        assert_eq!(xm[0].stat_id, "explicit.stat_1967051901");
        assert_eq!(xm[1].stat_id, "explicit.stat_2250681686");
        assert_eq!(xm[1].value, Some(2.0));

        let desec_boots = mk_item(
            "Boots",
            "Embossed Boots",
            true,
            vec![("+0.4 metres to Dodge Roll distance", "explicit", true)],
        );
        let dbm = match_item_mods_to_trade2(&desec_boots);
        assert_eq!(dbm[0].stat_id, "desecrated.stat_258119672");

        let desec_belt = mk_item(
            "Belt",
            "Linen Belt",
            false,
            vec![("Charms gain 0.15 charges per Second", "explicit", true)],
        );
        let dlm = match_item_mods_to_trade2(&desec_belt);
        assert_eq!(dlm[0].stat_id, "desecrated.stat_185580205");

        // 4. Spirit cost coverage for 1.0 Skeletal Minions, Metagems, and Spirit Supports
        use crate::pob_engine::live_sync::{spirit_cost_for_skill_id, support_spirit_cost_for_id};
        assert_eq!(spirit_cost_for_skill_id("Skeletal Sniper"), Some(90));
        assert_eq!(spirit_cost_for_skill_id("Skeletal Frost Mage"), Some(120));
        assert_eq!(spirit_cost_for_skill_id("Skeletal Brute"), Some(165));
        assert_eq!(spirit_cost_for_skill_id("Barrier Invocation"), Some(30));
        assert_eq!(spirit_cost_for_skill_id("Dead Ringer"), Some(100));
        assert_eq!(support_spirit_cost_for_id("Seraph's Heart"), (45, 1.0));
        assert_eq!(support_spirit_cost_for_id("Catha's Brilliance"), (0, 1.25));
        assert_eq!(support_spirit_cost_for_id("Healing Runes"), (10, 1.0));

        // 5. Live PoB2 engine verification:
        //    (a) Ambiguous 1.0 gem names ("Skeletal Sniper", "Elemental Penetration", "Unleash" Support) resolve cleanly!
        //    (b) list_gems() has Unleash as Support (NOT overwritten by Staff Active Unleash!) and zero item-only duplicates!
        //    (c) Ring & Belt Craft Analyzer strips genesis_tree_* tags (no +1 Spell on Ring, no flat ES on Belt)!
        //    (d) Critical Spell Damage Bonus (stat_274716455) is tested & ranked in Wand DPS weights!
        let handle = PoBEngineHandle::spawn(None);
        handle
            .wait_until_ready(Duration::from_secs(30))
            .expect("PoB2 engine must boot");

        let gem_cat = handle.list_gems(Duration::from_secs(10)).expect("list_gems must succeed");
        assert!(
            gem_cat.gems.iter().any(|g| g.name == "Unleash" && g.is_support),
            "list_gems() must include Unleash as a Support gem (never clobbered by Staff Unleash!)"
        );
        assert!(
            gem_cat.gems.iter().any(|g| g.name == "Skeletal Sniper" && !g.is_support),
            "list_gems() must include Skeletal Sniper active gem"
        );
        assert!(
            gem_cat.gems.iter().any(|g| g.name == "Elemental Penetration" && g.is_support),
            "list_gems() must include Elemental Penetration support gem"
        );

        let mut live = LiveState::default();
        live.character.name = "V709Tester".into();
        live.character.class = "Infernalist".into();
        live.character.level = 68;
        live.location.area_code = "Map_T1".into();
        live.location.area_level = Some(68);
        live.achievements_seen = vec!["FRAct6Complete".into()];
        live.custom_skills = Some(vec![
            PobSkillGroupInput {
                label: "Skeletal Sniper".into(),
                role: "clear".into(),
                enabled: true,
                include_in_full_dps: true,
                weapon_set: 0,
                gems: vec![
                    PobGemInput { name: "Skeletal Sniper".into(), game_id: None, level: 16, quality: 0, enabled: true, count: 1, ..Default::default() },
                    PobGemInput { name: "Elemental Penetration".into(), game_id: None, level: 1, quality: 0, enabled: true, count: 1, ..Default::default() },
                ],
            },
            PobSkillGroupInput {
                label: "Spark".into(),
                role: "boss".into(),
                enabled: true,
                include_in_full_dps: false,
                weapon_set: 0,
                gems: vec![
                    PobGemInput { name: "Spark".into(), game_id: None, level: 16, quality: 0, enabled: true, count: 1, ..Default::default() },
                    PobGemInput { name: "Unleash".into(), game_id: None, level: 1, quality: 0, enabled: true, count: 1, ..Default::default() },
                ],
            },
        ]);
        let input = build_character_input_from_live(&live, None, None);
        let sheet = handle
            .sync_character(input, true, Duration::from_secs(15))
            .expect("V709 sync with ambiguous gem names must succeed");
        assert_eq!(sheet.clear_skill_name, "Skeletal Sniper", "Skeletal Sniper must bind cleanly without ambiguous-gem failure!");
        assert!(sheet.metrics.combined_dps > 0.0, "Skeletal Sniper DPS must be > 0 (got {})", sheet.metrics.combined_dps);

        // Ring Craft Analyzer must NOT offer genesis_tree_caster +1 Spell Skills or Minion Damage on normal Exalt!
        let ring_craft = handle
            .analyze_craft(
                PobCraftAnalysisRequest {
                    raw_text: "Item Class: Rings\nRarity: Rare\nTest Band\nSapphire Ring\n--------\nItem Level: 75\n--------\n+25% to Cold Resistance (implicit)\n--------\n+70 to maximum Life\n+30% to Fire Resistance".into(),
                    slot_name: Some("Ring 1".into()),
                    mode: "quick".into(),
                },
                Duration::from_secs(15),
            )
            .expect("Ring craft analysis must succeed");
        assert!(
            !ring_craft.groups.iter().any(|g| g.can_exalt && (g.top_text.contains("Level of all Spell Skills") || g.top_text.contains("Minions deal"))),
            "Normal Ring craft pool must NOT include genesis_tree_caster/minion mods!"
        );

        // Belt Craft Analyzer must NOT offer genesis_tree_caster flat Energy Shield on normal Exalt!
        let belt_craft = handle
            .analyze_craft(
                PobCraftAnalysisRequest {
                    raw_text: "Item Class: Belts\nRarity: Rare\nTest Sash\nLinen Belt\n--------\nItem Level: 75\n--------\n+70 to maximum Life\n+30% to Fire Resistance".into(),
                    slot_name: Some("Belt".into()),
                    mode: "quick".into(),
                },
                Duration::from_secs(15),
            )
            .expect("Belt craft analysis must succeed");
        assert!(
            !belt_craft.groups.iter().any(|g| g.can_exalt && g.top_text.contains("to maximum Energy Shield")),
            "Normal Belt craft pool must NOT include genesis_tree_caster flat Energy Shield!"
        );

        handle.shutdown();
    }

    #[test]
    fn v710_shopper_prompt_parser_and_query_builder() {
        let catalog = Trade2StatCatalog::global();
        assert!(catalog.total_entries >= 9000);

        // 1. Kyle's chest request: Instant Buyout default, Body Armour, Cold Res + Life + Flat Spirit, <= 10ex
        let p1 = parse_shopper_prompt(
            "instant buy chest with cold res, life and spirit under 10ex",
            "Weapon 1",
            57,
            300.0,
            20.0,
            Some("weapon.crossbow"),
            None,
        );
        assert!(p1.instant_buyout_only);
        assert!(!p1.party_mode);
        assert_eq!(p1.slot, "Body Armour");
        assert_eq!(p1.trade_api_category.as_deref(), Some("armour.chest"));
        assert_eq!(p1.max_price_ex, Some(10.0));
        assert!(p1.wanted_mods.iter().any(|m| m.stat_id == "explicit.stat_4220027924")); // Cold Res
        assert!(p1.wanted_mods.iter().any(|m| m.stat_id == "explicit.stat_3299347043")); // Max Life
        assert!(p1.wanted_mods.iter().any(|m| m.stat_id == "explicit.stat_3981240776")); // Flat Spirit (Chest)

        let q1 = build_shopper_trade2_query(
            p1.trade_api_category.as_deref().unwrap_or(""),
            &p1.wanted_mods,
            None,
            "Conquerors of Wraeclast",
            &Trade2QueryOptions {
                max_level: Some(57),
                max_price: Some(10),
                status: Some("securable".into()),
                non_unique_only: true,
                ..Default::default()
            },
        );
        assert_eq!(q1.query_json["query"]["status"]["option"], json!("securable"));
        assert_eq!(q1.query_json["query"]["filters"]["req_filters"]["filters"]["lvl"]["max"], json!(57));
        assert_eq!(q1.query_json["query"]["filters"]["trade_filters"]["filters"]["price"]["max"], json!(10));
        assert_eq!(q1.query_json["query"]["stats"][0]["type"], json!("and"));
        assert_eq!(q1.filter_count, 3);

        // 2. Compound res + uncorrupted helmet: "fix my cold and chaos res on helmet under 15ex no corrupt"
        let p2 = parse_shopper_prompt(
            "fix my cold and chaos res on helmet under 15ex no corrupt",
            "Weapon 1",
            57,
            300.0,
            20.0,
            Some("weapon.crossbow"),
            None,
        );
        assert_eq!(p2.slot, "Helmet");
        assert!(p2.exclude_corrupted);
        assert_eq!(p2.max_price_ex, Some(15.0));
        assert!(p2.wanted_mods.iter().any(|m| m.stat_id == "explicit.stat_4220027924")); // Cold Res
        assert!(p2.wanted_mods.iter().any(|m| m.stat_id == "explicit.stat_2923486259")); // Chaos Res
        let q2 = build_shopper_trade2_query(
            p2.trade_api_category.as_deref().unwrap_or(""),
            &p2.wanted_mods,
            None,
            "Conquerors of Wraeclast",
            &Trade2QueryOptions {
                exclude_corrupted: p2.exclude_corrupted,
                status: Some("securable".into()),
                non_unique_only: true,
                ..Default::default()
            },
        );
        assert_eq!(q2.query_json["query"]["filters"]["misc_filters"]["filters"]["corrupted"]["option"], json!("false"));

        // 3. Party/Ally Shopping: "+3 minion rattling sceptre with ally damage under 5ex for friend"
        let p3 = parse_shopper_prompt(
            "+3 minion rattling sceptre with ally damage under 5ex for friend",
            "Weapon 1",
            57,
            300.0,
            20.0,
            Some("weapon.crossbow"),
            None,
        );
        assert!(p3.party_mode, "Rattling Sceptre for friend must trigger Ally / Custom mode!");
        assert_eq!(p3.base_type.as_deref(), Some("Rattling Sceptre"));
        assert_eq!(p3.trade_api_category.as_deref(), Some("weapon.sceptre"));
        assert_eq!(p3.max_price_ex, Some(5.0));
        let minion_mod = p3.wanted_mods.iter().find(|m| m.stat_id == "explicit.stat_2162097452").expect("+Minion Skills");
        assert_eq!(minion_mod.min, Some(3.0));
        assert!(p3.wanted_mods.iter().any(|m| m.stat_id == "explicit.stat_1798257884")); // Allies % Damage
        let q3 = build_shopper_trade2_query(
            p3.trade_api_category.as_deref().unwrap_or(""),
            &p3.wanted_mods,
            None,
            "Conquerors of Wraeclast",
            &Trade2QueryOptions {
                base_type: p3.base_type.clone(),
                max_price: Some(5),
                status: Some("securable".into()),
                non_unique_only: true,
                ..Default::default()
            },
        );
        assert_eq!(q3.query_json["query"]["type"], json!("Rattling Sceptre"));

        // 4. PoE 2 1.0 Caster Wand disambiguation: 40% more spell damage (586295982!), +3 cold spell, cast speed, 0.5 div
        let p4 = parse_shopper_prompt(
            "wand with 40% more spell damage, +3 cold spell and cast speed under 0.5 div",
            "Weapon 1",
            72,
            300.0,
            20.0,
            Some("weapon.crossbow"),
            None,
        );
        assert!(p4.party_mode, "Wand requested by Crossbow Merc must auto-activate Custom / Ally Shop!");
        assert_eq!(p4.trade_api_category.as_deref(), Some("weapon.wand"));
        assert_eq!(p4.max_price_ex, Some(150.0));
        let wand_more = p4.wanted_mods.iter().find(|m| m.stat_id == "explicit.stat_586295982").expect("Wand more Spell Damage 586295982");
        assert_eq!(wand_more.min, Some(40.0));
        let cold_lvl = p4.wanted_mods.iter().find(|m| m.stat_id == "explicit.stat_2254480358").expect("+3 Cold Spell");
        assert_eq!(cold_lvl.min, Some(3.0));
        assert!(p4.wanted_mods.iter().any(|m| m.stat_id == "explicit.stat_2891184298")); // Cast Speed
        assert!(!p4.wanted_mods.iter().any(|m| m.stat_id == "explicit.stat_124131830"), "Must NOT double-add +All Spell Skills when +Cold Spell matched!");

        // 5. Boots auto-inference + cheapest value sort + whisper opt-in
        let p5 = parse_shopper_prompt(
            "cheapest 25% move speed and 30% fire res lv 55 include whispers",
            "Weapon 1",
            57,
            300.0,
            20.0,
            Some("weapon.crossbow"),
            None,
        );
        assert!(!p5.instant_buyout_only);
        assert_eq!(p5.slot, "Boots");
        assert_eq!(p5.max_req_level, Some(55));
        assert!(p5.sort_price_asc);
        let ms_mod = p5.wanted_mods.iter().find(|m| m.stat_id == "explicit.stat_2250533757").expect("Move Speed");
        assert_eq!(ms_mod.min, Some(25.0));
        let fire_mod = p5.wanted_mods.iter().find(|m| m.stat_id == "explicit.stat_3372524247").expect("Fire Res");
        assert_eq!(fire_mod.min, Some(30.0));

        // 6. Crossbow move penalty (inverted max: -20!) + Ring flat ES guard (1.0 dead mod excluded!)
        let p6 = parse_shopper_prompt(
            "crossbow with 20% reduced move penalty and +4 proj under 20ex",
            "Weapon 1",
            60,
            300.0,
            20.0,
            Some("weapon.crossbow"),
            None,
        );
        assert!(!p6.party_mode);
        let pen = p6.wanted_mods.iter().find(|m| m.stat_id == "explicit.stat_2590797182").expect("Move Penalty");
        assert_eq!(pen.max, Some(-20.0));
        let proj = p6.wanted_mods.iter().find(|m| m.stat_id == "explicit.stat_1202301673").expect("+Proj");
        assert_eq!(proj.min, Some(4.0));

        let p7 = parse_shopper_prompt(
            "ring with energy shield and cold res",
            "Ring 1",
            60,
            300.0,
            20.0,
            Some("weapon.crossbow"),
            None,
        );
        assert!(!p7.wanted_mods.iter().any(|m| m.stat_id == "explicit.stat_3489782002"), "Dead 1.0 flat ES on Ring must NEVER be added!");
        assert!(p7.wanted_mods.iter().any(|m| m.stat_id == "explicit.stat_4220027924"));

        // 7. v7.2.0: Evasion Shield -> armour.buckler + Trap/Sword/Axe/Jewel/Charm/Flask shopper rules
        assert_eq!(item_type_to_trade_category("Shield", "Evasion"), "armour.buckler");
        assert_eq!(item_type_to_trade_category("Shield", "Armour"), "armour.shield");
        let p_trap = parse_shopper_prompt("trap with crit chance under 10ex", "Weapon 1", 60, 300.0, 20.0, None, None);
        assert_eq!(p_trap.trade_api_category.as_deref(), Some("weapon.trap"));
        let p_sword = parse_shopper_prompt("two hand sword with phys under 10ex", "Weapon 1", 60, 300.0, 20.0, None, None);
        assert_eq!(p_sword.trade_api_category.as_deref(), Some("weapon.twosword"));
        let p_axe = parse_shopper_prompt("axe with attack speed under 10ex", "Weapon 1", 60, 300.0, 20.0, None, None);
        assert_eq!(p_axe.trade_api_category.as_deref(), Some("weapon.oneaxe"));
        let p_jwl = parse_shopper_prompt("jewel with life under 5ex", "Weapon 1", 60, 300.0, 20.0, None, None);
        assert_eq!(p_jwl.trade_api_category.as_deref(), Some("jewel"));
        let p_charm = parse_shopper_prompt("charm under 5ex", "Weapon 1", 60, 300.0, 20.0, None, None);
        assert_eq!(p_charm.slot, "Charm 1");
        let p_flask = parse_shopper_prompt("mana flask under 5ex", "Weapon 1", 60, 300.0, 20.0, None, None);
        assert_eq!(p_flask.trade_api_category.as_deref(), Some("flask.mana"));
    }

    #[test]
    fn v740_shopper_unique_name_and_sceptre_spirit_filters() {
        let catalog = Trade2StatCatalog::global();
        assert!(catalog.total_entries >= 9000);

        // 1. Explicit unique:"Ingenuity" -> query.name="Ingenuity", rarity="unique", omits rare-only count fallback!
        let p_ing = parse_shopper_prompt(
            r#"unique:"Ingenuity" under 10 div"#,
            "Belt",
            90,
            300.0,
            20.0,
            Some("weapon.crossbow"),
            None,
        );
        assert_eq!(p_ing.unique_name.as_deref(), Some("Ingenuity"));
        assert!(!p_ing.non_unique_only);
        assert_eq!(p_ing.max_price_ex, Some(3000.0));
        assert!(p_ing.wanted_mods.is_empty());

        let dummy_weights = PobSlotWeightsResult {
            slot_name: "Belt".into(),
            item_category: "Belt".into(),
            trade_api_category: "accessory.belt".into(),
            mode: "balanced".into(),
            tested_mods: 2,
            equipped_name: "Test Belt".into(),
            blank_delta_dps_pct: 0.0,
            blank_delta_ehp_pct: 0.0,
            equipped_over_blank_dps_pct: 0.0,
            equipped_over_blank_ehp_pct: 0.0,
            equipped_over_blank_max_hit_pct: 0.0,
            weights: vec![PobStatWeight {
                stat_id: "explicit.stat_3299347043".into(),
                text: "# to maximum Life".into(),
                test_val: 100.0,
                total_gain_pct: 12.0,
                weight_per_point: 0.12,
                dps_pct: 0.0,
                ehp_pct: 12.0,
                worst_max_hit_pct: 12.0,
            }],
            calc_ms: 5,
            cached: false,
            error: None,
        };
        let q_ing = build_shopper_trade2_query(
            "accessory.belt",
            &p_ing.wanted_mods,
            Some(&dummy_weights),
            "Conquerors of Wraeclast",
            &Trade2QueryOptions {
                unique_name: p_ing.unique_name.clone(),
                max_price: Some(3000),
                status: Some("securable".into()),
                non_unique_only: p_ing.non_unique_only,
                ..Default::default()
            },
        );
        assert_eq!(q_ing.query_json["query"]["name"], json!("Ingenuity"));
        assert_eq!(
            q_ing.query_json["query"]["filters"]["type_filters"]["filters"]["rarity"]["option"],
            json!("unique")
        );
        assert_eq!(q_ing.query_json["query"]["stats"][0]["type"], json!("and"));
        assert_eq!(
            q_ing.query_json["query"]["stats"][0]["filters"].as_array().map(|a| a.len()),
            Some(0),
            "Unique query without explicit mods must NOT inject rare-only weight/count mod filters!"
        );

        // Multi-word quoted & unquoted unique tokens
        let p_morior = parse_shopper_prompt(
            r#"unique:"Morior Invictus" with cold res under 500 div"#,
            "Body Armour",
            92,
            300.0,
            20.0,
            None,
            None,
        );
        assert_eq!(p_morior.unique_name.as_deref(), Some("Morior Invictus"));
        assert_eq!(p_morior.max_price_ex, Some(150_000.0));
        assert!(p_morior.wanted_mods.iter().any(|m| m.stat_id == "explicit.stat_4220027924"));

        let p_unquoted = parse_shopper_prompt("unique:Headhunter", "Belt", 90, 300.0, 20.0, None, None);
        assert_eq!(p_unquoted.unique_name.as_deref(), Some("Headhunter"));

        // 2. Sceptre Spirit equipment filter (both shopper query & build_equipment_filter_defaults!)
        let p_scep = parse_shopper_prompt(
            "rattling sceptre with 160 spirit and +3 minion under 20ex",
            "Weapon 2",
            80,
            300.0,
            20.0,
            Some("weapon.sceptre"),
            None,
        );
        assert_eq!(p_scep.base_type.as_deref(), Some("Rattling Sceptre"));
        assert_eq!(p_scep.min_spirit, Some(160.0));
        assert!(
            !p_scep.wanted_mods.iter().any(|m| m.stat_id == "explicit.stat_3984865854"),
            "Total Sceptre Spirit >= 100 should use equipment_filters.spirit, not impossible % Spirit >= 160!"
        );

        // Non-ASCII UTF-8 safety around spirit token (em-dash + >= sign must never panic and must extract 120!)
        let p_utf8 = parse_shopper_prompt(
            "sceptre — ≥120 spirit under 50ex",
            "Weapon 2",
            80,
            300.0,
            20.0,
            Some("weapon.sceptre"),
            None,
        );
        assert_eq!(p_utf8.min_spirit, Some(120.0));
        assert_eq!(p_utf8.max_price_ex, Some(50.0));
        let q_scep = build_shopper_trade2_query(
            p_scep.trade_api_category.as_deref().unwrap_or(""),
            &p_scep.wanted_mods,
            None,
            "Conquerors of Wraeclast",
            &Trade2QueryOptions {
                base_type: p_scep.base_type.clone(),
                min_spirit: p_scep.min_spirit,
                max_price: Some(20),
                status: Some("securable".into()),
                non_unique_only: true,
                ..Default::default()
            },
        );
        assert_eq!(
            q_scep.query_json["query"]["filters"]["equipment_filters"]["filters"]["spirit"]["min"],
            json!(160.0)
        );

        let parsed_sceptre = PobParsedItemInfo {
            name: "Spirit Stick".into(),
            title: "Spirit Stick".into(),
            base_name: "Rattling Sceptre".into(),
            rarity: "RARE".into(),
            item_type: "Sceptre".into(),
            item_level: 80,
            spirit_value: 165,
            ..Default::default()
        };
        let scep_defs = build_equipment_filter_defaults(&parsed_sceptre);
        let sp_def = scep_defs
            .iter()
            .find(|d| d.key == "spirit")
            .expect("Sceptre equipment filter defaults must include spirit");
        assert_eq!(sp_def.min_exact, 165.0);
        assert_eq!(sp_def.min_relaxed, 140.0);

        let parsed_solar = PobParsedItemInfo {
            name: "Radiant Neck".into(),
            title: "Radiant Neck".into(),
            base_name: "Solar Amulet".into(),
            rarity: "RARE".into(),
            item_type: "Amulet".into(),
            item_level: 80,
            mod_lines: vec![
                PobParsedModLine {
                    line: "+15 to Spirit".into(),
                    category: "implicit".into(),
                    parsed: true,
                    ..Default::default()
                },
                PobParsedModLine {
                    line: "+45 to Spirit".into(),
                    category: "explicit".into(),
                    parsed: true,
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let solar_defs = build_equipment_filter_defaults(&parsed_solar);
        assert!(solar_defs.iter().any(|d| d.key == "spirit" && d.min_exact == 60.0));
    }

    #[test]
    fn v800_duplicate_stat_sum_discrete_clamping_defaults_and_misc_filters() {
        let catalog = Trade2StatCatalog::global();
        assert!(catalog.total_entries >= 9000);

        // 1. Pure + Hybrid same-stat_id summation (165% + 72% = 237% Physical Damage -> min_relaxed 201)
        let phys_xbow = PobParsedItemInfo {
            name: "Viper Siege".into(),
            title: "Viper Siege".into(),
            base_name: "Bombard Crossbow".into(),
            rarity: "RARE".into(),
            item_type: "Crossbow".into(),
            item_level: 82,
            sockets: 3,
            weapon: Some(PobParsedWeaponInfo {
                total_dps: 620.0,
                phys_dps: 620.0,
                ele_dps: 0.0,
                chaos_dps: 0.0,
                attack_rate: 1.7,
                crit_chance: 7.5,
            }),
            mod_lines: vec![
                PobParsedModLine {
                    line: "165% increased Physical Damage".into(),
                    category: "explicit".into(),
                    parsed: true,
                    ..Default::default()
                },
                PobParsedModLine {
                    line: "72% increased Physical Damage".into(),
                    category: "explicit".into(),
                    parsed: true,
                    ..Default::default()
                },
                PobParsedModLine {
                    line: "+5 to Level of all Projectile Skills".into(),
                    category: "explicit".into(),
                    parsed: true,
                    ..Default::default()
                },
                PobParsedModLine {
                    line: "Leeches 5% of Physical Damage as Mana".into(),
                    category: "explicit".into(),
                    parsed: true,
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let xbow_matched = match_item_mods_to_trade2(&phys_xbow);
        let phys_mod = xbow_matched
            .iter()
            .find(|m| m.stat_id == "explicit.stat_1509134228")
            .expect("summed Physical Damage must match");
        assert_eq!(phys_mod.value, Some(237.0), "165% + 72% must sum to 237%");
        assert_eq!(phys_mod.min_exact, Some(237.0));
        assert_eq!(phys_mod.min_relaxed, Some(201.0));
        assert!(phys_mod.default_checked);

        // +5 Projectile Skills must keep exact min = 5 (NEVER 4!)
        let proj_mod = xbow_matched
            .iter()
            .find(|m| m.raw_line.contains("Projectile Skills"))
            .expect("+5 Projectile Skills must match");
        assert_eq!(proj_mod.min_relaxed, Some(5.0));
        assert!(proj_mod.default_checked);

        // Physical Damage leech must NOT force prefer_local = true
        assert!(!should_prefer_local(&phys_xbow, "Leeches 5% of Physical Damage as Mana"));

        // 3-socket 2H Crossbow auto-checks rune_sockets
        let xbow_eq = build_equipment_filter_defaults(&phys_xbow);
        let sock_def = xbow_eq
            .iter()
            .find(|d| d.key == "rune_sockets")
            .expect("3-socket crossbow must expose rune_sockets");
        assert!(sock_def.default_checked);

        // 2. Discrete +1 Skills, 35%/30%/25%/20% Movement Speed breakpoints, and fractional < 10 crit
        let boots_and_focus = PobParsedItemInfo {
            name: "Windstep".into(),
            title: "Windstep".into(),
            base_name: "Embossed Boots".into(),
            rarity: "RARE".into(),
            item_type: "Boots".into(),
            item_level: 80,
            sockets: 2,
            armour: Some(PobParsedArmourInfo {
                armour: 0,
                evasion: 180,
                energy_shield: 0,
                ward: 0,
                block_chance: 0.0,
            }),
            mod_lines: vec![
                PobParsedModLine {
                    line: "35% increased Movement Speed".into(),
                    category: "explicit".into(),
                    parsed: true,
                    ..Default::default()
                },
                PobParsedModLine {
                    line: "+1 to Level of all Spell Skills".into(),
                    category: "explicit".into(),
                    parsed: true,
                    ..Default::default()
                },
                PobParsedModLine {
                    line: "+2.5% to Critical Hit Chance".into(),
                    category: "explicit".into(),
                    parsed: true,
                    ..Default::default()
                },
                PobParsedModLine {
                    line: "12% increased Block chance".into(),
                    category: "explicit".into(),
                    parsed: true,
                    ..Default::default()
                },
                PobParsedModLine {
                    line: "25% increased Energy Shield Recharge Rate".into(),
                    category: "explicit".into(),
                    parsed: true,
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let bf_matched = match_item_mods_to_trade2(&boots_and_focus);
        let ms_mod = bf_matched.iter().find(|m| m.raw_line.contains("Movement Speed")).unwrap();
        assert_eq!(ms_mod.min_relaxed, Some(35.0), "35% MS must snap to 35");
        let plus1_mod = bf_matched.iter().find(|m| m.raw_line.contains("Level of all Spell Skills")).unwrap();
        assert_eq!(plus1_mod.min_relaxed, Some(1.0), "+1 Skills must NEVER drop to 0");
        let frac_crit = bf_matched.iter().find(|m| m.raw_line.contains("+2.5%")).unwrap();
        assert_eq!(frac_crit.min_relaxed, Some(2.1), "+2.5% crit must round down to 2.1, not truncate to 2");

        // Block chance on Boots & ES Recharge Rate must NOT force local
        let blk_mod = bf_matched.iter().find(|m| m.raw_line.contains("Block chance")).unwrap();
        assert_eq!(blk_mod.stat_id, "explicit.stat_4147897060", "Block chance on Boots must pick global stat");
        assert!(!should_prefer_local(&boots_and_focus, "25% increased Energy Shield Recharge Rate"));
        // 2-socket Boots (normal max 1) auto-checks rune_sockets
        let boots_eq = build_equipment_filter_defaults(&boots_and_focus);
        assert!(boots_eq.iter().any(|d| d.key == "rune_sockets" && d.default_checked));

        // 3. High-value defaults: Rarity, Mana, Allocates enchant checked; +9 Life, low res, armour break, ally junk unchecked;
        //    2+ ele resists swap to pseudo_total_elemental_resistance and cap total auto-checked <= 5!
        let rich_amulet = PobParsedItemInfo {
            name: "Doom Locket".into(),
            title: "Doom Locket".into(),
            base_name: "Stellar Amulet".into(),
            rarity: "RARE".into(),
            item_type: "Amulet".into(),
            item_level: 81,
            mod_lines: vec![
                PobParsedModLine {
                    line: "Allocates Doomsayer".into(),
                    category: "enchant".into(),
                    parsed: true,
                    ..Default::default()
                },
                PobParsedModLine {
                    line: "26% increased Rarity of Items found".into(),
                    category: "explicit".into(),
                    parsed: true,
                    ..Default::default()
                },
                PobParsedModLine {
                    line: "+95 to maximum Mana".into(),
                    category: "explicit".into(),
                    parsed: true,
                    ..Default::default()
                },
                PobParsedModLine {
                    line: "+9 to maximum Life".into(),
                    category: "explicit".into(),
                    parsed: true,
                    ..Default::default()
                },
                PobParsedModLine {
                    line: "+32% to Fire Resistance".into(),
                    category: "explicit".into(),
                    parsed: true,
                    ..Default::default()
                },
                PobParsedModLine {
                    line: "+30% to Cold Resistance".into(),
                    category: "explicit".into(),
                    parsed: true,
                    ..Default::default()
                },
                PobParsedModLine {
                    line: "25% increased Armour Break Duration".into(),
                    category: "explicit".into(),
                    parsed: true,
                    ..Default::default()
                },
                PobParsedModLine {
                    line: "Allies in your Presence have +140 to Accuracy Rating".into(),
                    category: "explicit".into(),
                    parsed: true,
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let amu_matched = match_item_mods_to_trade2(&rich_amulet);
        let amu_pseudos = build_pseudo_mods_for_item(&rich_amulet);
        assert!(amu_matched.iter().any(|m| m.raw_line == "Allocates Doomsayer" && m.default_checked));
        assert!(amu_matched.iter().any(|m| m.raw_line.contains("Rarity of Items found") && m.default_checked));
        assert!(amu_matched.iter().any(|m| m.raw_line.contains("maximum Mana") && m.default_checked));
        assert!(amu_matched.iter().any(|m| m.raw_line == "+9 to maximum Life" && !m.default_checked));
        assert!(amu_matched.iter().any(|m| m.raw_line.contains("Armour Break") && !m.default_checked));
        assert!(amu_matched.iter().any(|m| m.raw_line.contains("Accuracy Rating") && !m.default_checked));
        // Individual Fire & Cold res must be unchecked in favor of pseudo_total_elemental_resistance!
        assert!(amu_matched.iter().any(|m| m.raw_line.contains("Fire Resistance") && !m.default_checked));
        assert!(amu_matched.iter().any(|m| m.raw_line.contains("Cold Resistance") && !m.default_checked));
        assert!(amu_pseudos.iter().any(|p| p.stat_id == "pseudo.pseudo_total_elemental_resistance" && p.default_checked));

        let (def_sel, _) = build_default_price_check_selection(&amu_matched, &amu_pseudos, &[]);
        assert!(def_sel.len() <= 5, "Default selection must cap at <= 5 mods");
        assert!(def_sel.iter().any(|s| s.stat_id == "pseudo.pseudo_total_elemental_resistance"));

        // 4. misc_filters (corrupted, sanctified, ilvl, quality), statusMode ("securable" default), and anyExplicit rewrite!
        let opts = Trade2PriceCheckOptions {
            status_mode: None, // defaults to "securable"
            corrupted: Some(false),
            sanctified: Some(true),
            ilvl_min: Some(80),
            quality_min: Some(20),
            any_explicit: Some(true),
        };
        let q = build_rare_price_check_query_with_options(
            &rich_amulet,
            &[
                Trade2SelectedMod {
                    stat_id: "fractured.stat_3917489142".into(),
                    min: Some(22.0),
                    max: None,
                },
                Trade2SelectedMod {
                    stat_id: "desecrated.stat_1050105434".into(),
                    min: Some(80.0),
                    max: None,
                },
            ],
            None,
            "Conquerors of Wraeclast",
            false,
            &opts,
        );
        assert_eq!(q.query_json["query"]["status"]["option"], json!("securable"));
        let misc = &q.query_json["query"]["filters"]["misc_filters"]["filters"];
        assert_eq!(misc["corrupted"]["option"], json!("false"));
        assert_eq!(misc["sanctified"]["option"], json!("true"));
        assert_eq!(misc["ilvl"]["min"], json!(80));
        assert_eq!(misc["quality"]["min"], json!(20));
        let stat_ids: Vec<&str> = q.query_json["query"]["stats"][0]["filters"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|f| f["id"].as_str())
            .collect();
        assert_eq!(stat_ids, vec!["explicit.stat_3917489142", "explicit.stat_1050105434"]);
    }

    #[test]
    fn v840_trade2_shopper_budget_flask_ally_ward_and_any_explicit_summation() {
        let catalog = Trade2StatCatalog::global();
        assert!(catalog.total_entries >= 9000);

        // P4 P1-1: "30 chaos res under 15ex" picks 15ex, NOT 30 chaos!
        let p_chaos = parse_shopper_prompt(
            "ring with 30 chaos res under 15ex",
            "Ring 1",
            80,
            300.0,
            20.0,
            None,
            None,
        );
        assert_eq!(p_chaos.max_price_ex, Some(15.0));
        assert!(p_chaos.wanted_mods.iter().any(|m| m.stat_id == "explicit.stat_2923486259"));

        // P4 P1-2: Life/Mana flasks must NOT inject +Max Life or +Max Mana explicit mods!
        let p_lflask = parse_shopper_prompt("life flask under 10ex", "Flask 1", 70, 300.0, 20.0, None, None);
        assert!(!p_lflask.wanted_mods.iter().any(|m| m.stat_id == "explicit.stat_3299347043"));
        let p_mflask = parse_shopper_prompt("mana flask under 10ex", "Flask 2", 70, 300.0, 20.0, None, None);
        assert!(!p_mflask.wanted_mods.iter().any(|m| m.stat_id == "explicit.stat_1050105434"));

        // P4 P1-3: Belt ES uses global stat_3489782002; Jewel ES uses stat_2482852589; Rare Runic Ward uses stat_3336230913
        let p_belt_es = parse_shopper_prompt("belt with 40 energy shield", "Belt", 80, 300.0, 20.0, None, None);
        assert!(p_belt_es.wanted_mods.iter().any(|m| m.stat_id == "explicit.stat_3489782002"));
        let p_jewel_es = parse_shopper_prompt("jewel with 15 es", "Jewel 1", 80, 300.0, 20.0, None, None);
        assert!(p_jewel_es.wanted_mods.iter().any(|m| m.stat_id == "explicit.stat_2482852589"));
        let p_ward_chest = parse_shopper_prompt("chest with 120 runic ward", "Body Armour", 80, 300.0, 20.0, None, None);
        assert!(p_ward_chest.wanted_mods.iter().any(|m| m.stat_id == "explicit.stat_3336230913"));

        // P4 P1-4: Sceptre ally cast speed & ally ele res must NOT contaminate player cast speed / total ele res;
        //          "+3 lvl minion skills" must NOT set max_req_level = char_level + 3!
        let p_sceptre = parse_shopper_prompt(
            "sceptre with +3 lvl minion skills, ally cast speed and ally ele res under 20ex",
            "Weapon 2",
            80,
            300.0,
            20.0,
            None,
            None,
        );
        assert_eq!(p_sceptre.max_req_level, None);
        assert!(p_sceptre.wanted_mods.iter().any(|m| m.stat_id == "explicit.stat_289128254"));
        assert!(!p_sceptre.wanted_mods.iter().any(|m| m.stat_id == "explicit.stat_2891184298"));
        assert!(p_sceptre.wanted_mods.iter().any(|m| m.stat_id == "explicit.stat_3850614073"));
        assert!(!p_sceptre.wanted_mods.iter().any(|m| m.stat_id == "pseudo.pseudo_total_elemental_resistance"));

        // P4 P1-5: anyExplicit sums fractured + explicit into same explicit.stat_* bound
        let dummy_xbow = PobParsedItemInfo {
            name: "Fractured Bow".into(),
            title: "Fractured Bow".into(),
            base_name: "Bombard Crossbow".into(),
            rarity: "RARE".into(),
            item_type: "Crossbow".into(),
            ..Default::default()
        };
        let q_sum = build_rare_price_check_query_with_options(
            &dummy_xbow,
            &[
                Trade2SelectedMod {
                    stat_id: "fractured.stat_1509134228".into(),
                    min: Some(140.0),
                    max: None,
                },
                Trade2SelectedMod {
                    stat_id: "explicit.stat_1509134228".into(),
                    min: Some(55.0),
                    max: None,
                },
            ],
            None,
            "Conquerors of Wraeclast",
            false,
            &Trade2PriceCheckOptions {
                any_explicit: Some(true),
                ..Default::default()
            },
        );
        let filters = q_sum.query_json["query"]["stats"][0]["filters"].as_array().unwrap();
        assert_eq!(filters.len(), 1);
        assert_eq!(filters[0]["id"], json!("explicit.stat_1509134228"));
        assert_eq!(filters[0]["value"]["min"], json!(195.0));

        // P4 P2-5: Dead 1.0 stat_2768835289, securable unique URL, and Runic Ward equipment filter
        assert!(is_invalid_1_0_explicit_mod_for_category("weapon.wand", "explicit.stat_2768835289"));
        assert!(is_invalid_1_0_explicit_mod_for_category("weapon.staff", "explicit.stat_2768835289"));
        assert!(is_invalid_1_0_explicit_mod_for_category("armour.focus", "explicit.stat_2768835289"));

        let u_url = build_unique_search_url("Headhunter", "Heavy Belt", "Conquerors of Wraeclast");
        assert!(u_url.contains("securable"), "Unique search URL must default to securable: {u_url}");

        let ward_item = PobParsedItemInfo {
            name: "Verisium Plate".into(),
            title: "Verisium Plate".into(),
            base_name: "Verisium Plate".into(),
            rarity: "RARE".into(),
            item_type: "Body Armour".into(),
            armour: Some(PobParsedArmourInfo {
                armour: 200,
                evasion: 0,
                energy_shield: 0,
                ward: 140,
                block_chance: 0.0,
            }),
            ..Default::default()
        };
        let eq_defs = build_equipment_filter_defaults(&ward_item);
        assert!(eq_defs.iter().any(|d| d.key == "ward" && d.min_exact == 140.0));
        let eq_w = Trade2EquipmentFilters {
            ward: Some(Trade2MinMax { min: Some(120.0), max: None }),
            ..Default::default()
        };
        let q_w = build_rare_price_check_query(&ward_item, &[], Some(&eq_w), "Conquerors of Wraeclast", false);
        assert_eq!(q_w.query_json["query"]["filters"]["equipment_filters"]["filters"]["ward"]["min"], json!(120.0));
    }
}
