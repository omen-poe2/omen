//! Official PoE 2 Trade 2 stat catalog loader, template normalizer, and candidate disambiguator.

use super::{ATTACHED_RANGE_RE, NUM_RE, SLOT_SPECIFIC_STAT_HASHES};
use crate::pob_engine::resolve_pob2_bundle_dir;
use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::{Arc, RwLock};

static WS_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"\s+").unwrap());
// Unrolled range e.g. `+(50-70)` -> `+#` (L4!)
static UNROLLED_RANGE_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"\([+-]?\d+(?:\.\d+)?-[+-]?\d+(?:\.\d+)?\)").unwrap());

/// Unlabeled local stat hashes in `trade2_stats.json` that share identical text with global stats (M2 + v7.0.9).
const UNLABELED_LOCAL_STAT_HASHES: &[&str] = &[
    "stat_2375316951", // #% increased Critical Hit Chance (local martial weapon vs global stat_587431675)
    "stat_3984865854", // #% increased Spirit (local Sceptre vs global Chest stat_1416406066)
    "stat_774059442",  // # to maximum Runic Ward (local Armour vs global Amulet/Weapon stat_3336230913)
];

/// Canonical PoE 2 1.0 stat hashes preferred when `trade2_stats.json` lists multiple identical-text
/// entries in the same group (guards against JSON ordering drift and dead/alloy/rune-only duplicates):
/// - `stat_3981240776`: `# to Spirit` explicit/standard (vs idol/rune-only `stat_2704225257`)
/// - `stat_1379411836`: `# to all Attributes` explicit/standard (vs alloy hybrid `stat_2897413282`)
/// - `stat_1416292992`: `Has # Charm Slot` belt implicit/standard (vs dead 1.0 `AdditionalCharm1/2` `stat_2582079000`)
const PREFERRED_DUPLICATE_STAT_HASHES: &[&str] = &[
    "stat_3981240776",
    "stat_1379411836",
    "stat_1416292992",
];

fn pick_preferred_entry<'a>(items: &[&'a Trade2StatEntry]) -> Option<&'a Trade2StatEntry> {
    items
        .iter()
        .find(|c| {
            PREFERRED_DUPLICATE_STAT_HASHES
                .iter()
                .any(|h| c.id.ends_with(h))
        })
        .or_else(|| items.first())
        .copied()
}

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

pub(super) fn strip_qualifiers(raw: &str) -> (String, bool, Option<String>) {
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
            let exact_local: Vec<&Trade2StatEntry> = pool
                .iter()
                .copied()
                .filter(|c| c.slot_category == Some(cat) && c.is_local == prefer_local)
                .collect();
            if let Some(hit) = pick_preferred_entry(&exact_local) {
                return Some(hit);
            }
            let exact_cat: Vec<&Trade2StatEntry> = pool
                .iter()
                .copied()
                .filter(|c| c.slot_category == Some(cat))
                .collect();
            if let Some(hit) = pick_preferred_entry(&exact_cat) {
                return Some(hit);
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
            let qual_local: Vec<&Trade2StatEntry> = pool
                .iter()
                .copied()
                .filter(|c| c.qualifier.as_deref() == Some(iq) && c.is_local == prefer_local)
                .collect();
            if let Some(hit) = pick_preferred_entry(&qual_local) {
                return Some(hit);
            }
            let qual_any: Vec<&Trade2StatEntry> = pool
                .iter()
                .copied()
                .filter(|c| c.qualifier.as_deref() == Some(iq))
                .collect();
            if let Some(hit) = pick_preferred_entry(&qual_any) {
                return Some(hit);
            }
        }
        // 2. Local preference match (avoiding Jewel/Flask/Charm-specific stats on regular gear!)
        let regular_local: Vec<&Trade2StatEntry> = pool
            .iter()
            .copied()
            .filter(|c| {
                c.is_local == prefer_local
                    && !matches!(c.qualifier.as_deref(), Some("jewel" | "flask" | "charm"))
            })
            .collect();
        if let Some(hit) = pick_preferred_entry(&regular_local) {
            return Some(hit);
        }
        let any_local: Vec<&Trade2StatEntry> = pool
            .iter()
            .copied()
            .filter(|c| c.is_local == prefer_local)
            .collect();
        if let Some(hit) = pick_preferred_entry(&any_local) {
            return Some(hit);
        }
        pick_preferred_entry(&pool)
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
        // Belt `Has # Charm Slot` is a Belt implicit (`implicit.stat_1416292992`); PoE 2 1.0's
        // `explicit.stat_2582079000` (`AdditionalCharm1/2`) has `weightVal = {0, 0}` on Belt.
        if tpl == "has # charm slot"
            && (primary_group == "implicit" || trade_category == Some("accessory.belt"))
        {
            if let Some(cands) = self
                .by_group_template
                .get(&("implicit".to_string(), tpl.to_string()))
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
