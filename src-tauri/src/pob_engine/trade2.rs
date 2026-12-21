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
        let pairs: [(&str, &Option<Trade2MinMax>); 11] = [
            ("dps", &self.dps),
            ("pdps", &self.pdps),
            ("edps", &self.edps),
            ("aps", &self.aps),
            ("crit", &self.crit),
            ("ar", &self.ar),
            ("ev", &self.ev),
            ("es", &self.es),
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
        if parsed.weapon.is_some() {
            return lo.contains("physical damage")
                || lo.contains("adds ")
                || lo.contains("attack speed")
                || lo.contains("critical hit chance")
                || lo.contains("accuracy rating");
        }
    }
    if parsed.armour.is_some() {
        return lo.contains("armour")
            || lo.contains("evasion")
            || lo.contains("energy shield")
            || lo.contains("runic ward")
            || lo.contains("block chance");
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

fn is_high_value_default_mod(mod_line: &str, category: &str) -> bool {
    if category == "rune" || category == "enchant" {
        return false;
    }
    let lo = mod_line.to_ascii_lowercase();
    if lo.contains("light radius")
        || lo.contains("stun duration")
        || lo.contains("thorns")
        || lo.contains("attribute requirements")
        || lo.contains("life regeneration")
    {
        return false;
    }
    lo.contains("maximum life")
        || lo.contains("energy shield")
        || lo.contains("runic ward")
        || lo.contains("resistance")
        || lo.contains("movement speed")
        || lo.contains("attack speed")
        || lo.contains("skill speed")
        || lo.contains("cast speed")
        || lo.contains("spell damage")
        || lo.contains("as extra ")
        || lo.contains("physical damage")
        || lo.contains("adds ")
        || lo.contains("level of all")
        || lo.contains("critical")
        || lo.contains("spirit")
        || lo.contains("evasion")
        || lo.contains("armour")
        || lo.contains("deflect")
        || lo.contains("leech")
        || lo.contains("charm slot")
        || lo.contains("additional arrow")
        || lo.contains("additional bolt")
        || lo.contains("cooldown use")
        || lo.contains("additional curse")
        || lo.contains("all attributes")
        || lo.contains("allies in your presence")
        || lo.contains("minion")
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
pub fn match_item_mods_to_trade2(parsed: &PobParsedItemInfo) -> Vec<Trade2MatchedMod> {
    let catalog = Trade2StatCatalog::global();
    let mut out = Vec::new();
    let mut seen_ids: HashSet<String> = HashSet::new();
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
            if !seen_ids.insert(entry.id.clone()) {
                continue;
            }
            let raw_val = extract_mod_scalar_value_for_entry(&ml.line, &entry.text, &entry.fixed_nums);
            let (value, bound_is_max, min_exact, min_relaxed, max_exact, max_relaxed) =
                match (raw_val, inverted) {
                    (None, inv) => (None, inv, None, None, None, None),
                    (Some(v), true) => {
                        // Inverse stat (e.g. `20% reduced Attribute Requirements` -> `#% increased ...` with `max: -20`, relaxed `-17`, C4!)
                        let neg = -v;
                        let exact = (neg * 10.0).ceil() / 10.0;
                        let relaxed = if v > 0.0 {
                            -((v * 0.85).floor())
                        } else {
                            exact
                        };
                        (Some(neg), true, None, None, Some(exact), Some(relaxed))
                    }
                    (Some(v), false) => {
                        let exact = (v * 10.0).floor() / 10.0;
                        let relaxed = if v > 0.0 {
                            (v * 0.85).floor()
                        } else if v < 0.0 {
                            // Negative stat (e.g. `-10% to all Elemental Resistances`): relax 15% worse -> `-12` (C4!)
                            (v * 1.15).floor()
                        } else {
                            0.0
                        };
                        (Some(v), false, Some(exact), Some(relaxed), None, None)
                    }
                };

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
                default_checked: is_high_value_default_mod(&ml.line, effective_cat),
            });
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
    let status_opt = opts.status.as_deref().unwrap_or("available");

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

    let query_json = json!({
        "query": {
            "status": { "option": status_opt },
            "filters": Value::Object(filters),
            "stats": stats_arr
        },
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
    let status_opt = opts.status.as_deref().unwrap_or("available");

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
    let sort_obj = if is_attack_weapon {
        json!({ "dps": "desc" })
    } else if has_budget {
        json!({ "price": "desc" })
    } else {
        json!({ "price": "asc" })
    };

    let query_json = json!({
        "query": {
            "status": { "option": status_opt },
            "filters": Value::Object(filters),
            "stats": stats_arr
        },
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

    if parsed.sockets >= 2 {
        let v = parsed.sockets as f64;
        out.push(Trade2EquipmentFilterDefault {
            key: "rune_sockets".to_string(),
            label: "Sockets".to_string(),
            value: v,
            min_exact: v,
            min_relaxed: v,
            default_checked: false,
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
    let mut push_pseudo = |id: &str, text: &str, label: String, val: f64| {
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
            default_checked: false,
        });
    };

    if ele_res_sources >= 2 && ele_res >= 20.0 {
        push_pseudo(
            "pseudo.pseudo_total_elemental_resistance",
            "+#% total Elemental Resistance",
            format!("+{:.0}% total Elemental Resistance", ele_res),
            ele_res,
        );
    }
    if chaos_res > 0.0 && ele_res > 0.0 {
        let total_res = ele_res + chaos_res;
        push_pseudo(
            "pseudo.pseudo_total_resistance",
            "+#% total Resistance",
            format!("+{:.0}% total Resistance (incl. Chaos)", total_res),
            total_res,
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
        );
    }

    out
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

    let mut and_filters: Vec<Value> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for m in selected_mods {
        if and_filters.len() >= 12 {
            break;
        }
        if !catalog.valid_ids.is_empty() && !catalog.is_valid_stat_id(&m.stat_id) {
            continue;
        }
        if !seen.insert(m.stat_id.clone()) {
            continue;
        }
        let mut val_map = Map::new();
        if let Some(mn) = m.min.filter(|v| v.is_finite()) {
            val_map.insert("min".to_string(), json!(mn));
        }
        if let Some(mx) = m.max.filter(|v| v.is_finite()) {
            val_map.insert("max".to_string(), json!(mx));
        }
        and_filters.push(json!({
            "id": m.stat_id,
            "value": Value::Object(val_map)
        }));
    }

    let mut query_body = Map::new();
    query_body.insert("status".to_string(), json!({ "option": "available" }));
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
        filter_count: and_filters.len() + eq_filter_count,
        complexity_used: 8 + and_filters.len() * 4 + eq_filter_count * 3,
        trade_api_category: trade_cat.to_string(),
    }
}

/// Builds an official PoE 2 Trade 2 search URL for a specific Unique item sorted by price ascending.
pub fn build_unique_search_url(name: &str, base_name: &str, league: &str) -> String {
    let mut query_body = Map::new();
    query_body.insert("status".to_string(), json!({ "option": "available" }));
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
        status: Some("available".to_string()),
        min_weight: None,
        non_unique_only: true,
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
        .map(|u| {
            let name_key = u.name.trim().to_lowercase();
            let full_key = format!("{} {}", u.name.trim(), u.base_name.trim()).to_lowercase();
            let rec_price = price_cache
                .by_name
                .get(&name_key)
                .or_else(|| price_cache.by_text.get(&name_key))
                .or_else(|| price_cache.by_text.get(&full_key))
                .map(|r| r.current_price);
            let (price_exalted, price_divine, price_display) = match rec_price {
                Some(ex) if ex.is_finite() && ex >= div_rate => {
                    let dv = (ex / div_rate * 10.0).round() / 10.0;
                    (Some((ex * 10.0).round() / 10.0), Some(dv), format!("{dv:.1} div"))
                }
                Some(ex) if ex.is_finite() && ex >= 1.0 => {
                    (Some(ex.round()), None, format!("{:.0} ex", ex.round()))
                }
                Some(ex) if ex.is_finite() && ex > 0.0 => {
                    let ex_r = (ex * 10.0).round() / 10.0;
                    (Some(ex_r), None, format!("{ex_r:.1} ex"))
                }
                _ => (None, None, "Check Trade".to_string()),
            };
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
                    fractured: false,
                    crafted: false,
                    desecrated: false,
                    parsed: true,
                },
                // `# to #` + trailing `per 20 Intelligence` (C2)
                PobParsedModLine {
                    line: "Adds 1 to 10 Lightning Damage to Attacks per 20 Intelligence".into(),
                    category: "explicit".into(),
                    fractured: false,
                    crafted: false,
                    desecrated: false,
                    parsed: true,
                },
                // Zero-placeholder stat with embedded number 60 (C2: must return value = None!)
                PobParsedModLine {
                    line: "When you kill a Rare monster, you gain its Modifiers for 60 seconds".into(),
                    category: "explicit".into(),
                    fractured: false,
                    crafted: false,
                    desecrated: false,
                    parsed: true,
                },
                // Inverse `reduced` stat -> matches `increased` with negated `max` bound (C4!)
                PobParsedModLine {
                    line: "20% reduced Attribute Requirements".into(),
                    category: "explicit".into(),
                    fractured: false,
                    crafted: false,
                    desecrated: false,
                    parsed: true,
                },
                // Plural Charm Slots (C4!)
                PobParsedModLine {
                    line: "Has 2 Charm Slots".into(),
                    category: "implicit".into(),
                    fractured: false,
                    crafted: false,
                    desecrated: false,
                    parsed: true,
                },
                // Singular "an additional Arrow" (C4!)
                PobParsedModLine {
                    line: "Bow Attacks fire an additional Arrow".into(),
                    category: "explicit".into(),
                    fractured: false,
                    crafted: false,
                    desecrated: false,
                    parsed: true,
                },
                // Negative resist relaxation (C4: -10% -> relaxed -12%, not -10%!)
                PobParsedModLine {
                    line: "-10% to all Elemental Resistances".into(),
                    category: "explicit".into(),
                    fractured: false,
                    crafted: false,
                    desecrated: false,
                    parsed: true,
                },
            ],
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
            sub_type: String::new(),
            item_level: 75,
            quality: 0,
            corrupted: false,
            sockets: 0,
            runes: Vec::new(),
            requirements: Default::default(),
            weapon: Some(PobParsedWeaponInfo {
                total_dps: 400.0,
                phys_dps: 400.0,
                ele_dps: 0.0,
                chaos_dps: 0.0,
                attack_rate: 1.6,
                crit_chance: 6.5,
            }),
            armour: None,
            mod_lines: vec![PobParsedModLine {
                line: "25% increased Critical Hit Chance".into(),
                category: "explicit".into(),
                fractured: false,
                crafted: false,
                desecrated: false,
                parsed: true,
            }],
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
            sub_type: String::new(),
            item_level: 72,
            quality: 0,
            corrupted: false,
            sockets: 0,
            runes: Vec::new(),
            requirements: Default::default(),
            weapon: None,
            armour: None,
            mod_lines: vec![
                PobParsedModLine { line: "+10% to all Elemental Resistances".into(), category: "implicit".into(), fractured: false, crafted: false, desecrated: false, parsed: true },
                PobParsedModLine { line: "+32% to Fire Resistance".into(), category: "explicit".into(), fractured: false, crafted: false, desecrated: false, parsed: true },
                PobParsedModLine { line: "+28% to Cold and Lightning Resistances".into(), category: "explicit".into(), fractured: false, crafted: false, desecrated: false, parsed: true },
                PobParsedModLine { line: "+19% to Chaos Resistance".into(), category: "explicit".into(), fractured: false, crafted: false, desecrated: false, parsed: true },
                PobParsedModLine { line: "+65 to maximum Life".into(), category: "explicit".into(), fractured: false, crafted: false, desecrated: false, parsed: true },
                PobParsedModLine { line: "+25 to Strength".into(), category: "explicit".into(), fractured: false, crafted: false, desecrated: false, parsed: true },
                PobParsedModLine { line: "+20 to Dexterity".into(), category: "explicit".into(), fractured: false, crafted: false, desecrated: false, parsed: true },
                // Rune line must NOT inflate pseudo totals!
                PobParsedModLine { line: "+12% to Fire Resistance".into(), category: "rune".into(), fractured: false, crafted: false, desecrated: false, parsed: true },
            ],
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
                status: Some("available".into()),
                min_weight: None,
                non_unique_only: true,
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
            sub_type: String::new(),
            item_level: 78,
            quality: 0,
            corrupted: false,
            sockets: 0,
            runes: Vec::new(),
            requirements: Default::default(),
            weapon: None,
            armour: None,
            mod_lines: mods
                .into_iter()
                .map(|(line, cat, frac, craft, desc)| PobParsedModLine {
                    line: line.into(),
                    category: cat.into(),
                    fractured: frac,
                    crafted: craft,
                    desecrated: desc,
                    parsed: true,
                })
                .collect(),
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
            sub_type: String::new(),
            item_level: 82,
            quality: 0,
            corrupted: false,
            sockets: 0,
            runes: Vec::new(),
            requirements: Default::default(),
            weapon: None,
            armour: if has_armour {
                Some(PobParsedArmourInfo {
                    armour: 0,
                    evasion: 0,
                    energy_shield: 120,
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
                    fractured: false,
                    crafted: false,
                    desecrated: desc,
                    parsed: true,
                })
                .collect(),
        };

        // 1. Runic Ward Local (Body Armour) vs Global (Amulet)
        let ward_chest = mk_item("Body Armour", "Waxed Jacket", true, vec![("+120 to maximum Runic Ward", "explicit", false)]);
        let ward_amu = mk_item("Amulet", "Lunar Amulet", false, vec![("+42 to maximum Runic Ward", "explicit", false)]);
        assert_eq!(match_item_mods_to_trade2(&ward_chest)[0].stat_id, "explicit.stat_774059442");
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
                    PobGemInput { name: "Skeletal Sniper".into(), game_id: None, level: 16, quality: 0, enabled: true, count: 1 },
                    PobGemInput { name: "Elemental Penetration".into(), game_id: None, level: 1, quality: 0, enabled: true, count: 1 },
                ],
            },
            PobSkillGroupInput {
                label: "Spark".into(),
                role: "boss".into(),
                enabled: true,
                include_in_full_dps: false,
                weapon_set: 0,
                gems: vec![
                    PobGemInput { name: "Spark".into(), game_id: None, level: 16, quality: 0, enabled: true, count: 1 },
                    PobGemInput { name: "Unleash".into(), game_id: None, level: 1, quality: 0, enabled: true, count: 1 },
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
}
