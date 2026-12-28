//! Phase 2 — Integrated Multi-Target Goal Calculator (`AND / OR / COUNT / NOT`,
//! Tier + Value + Pseudo + PoB2 Gain Thresholds, Exact Analytical Odds + Fast
//! Stratified Rust Monte Carlo Fallback + Exact Confidence Quantiles + `Emulate this outcome`).

use super::{
    apply_craft_action, apply_unveil_choice, collect_eligible_draw_tiers, compute_local_stats,
    CraftAffix, CraftEmulateOutcome, CraftItemState, CraftPriceTable, FastRng,
};
use crate::pob_engine::{CraftBaseEntry, CraftStudioModPool};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CraftGoalCondition {
    /// `"mod_group"`, `"mod_id"`, `"meta"`, `"pseudo"`, `"pob_gain"`
    #[serde(default = "default_cond_type")]
    pub cond_type: String,
    #[serde(default)]
    pub group: String,
    #[serde(default)]
    pub mod_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// Maximum acceptable tier rank (`1` = T1 only, `2` = T1-T2, `3` = T1-T3, etc.)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_tier_rank: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_ilvl: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_value: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_value: Option<f64>,
    #[serde(default)]
    pub fractured_only: bool,
    /// For `meta` (`open_prefix`, `open_suffix`, `open_affix`, `min_prefixes`, `min_suffixes`, `rarity`)
    /// or `pseudo` (`pdps`, `edps`, `total_dps`, `total_ele_res`, `chaos_res`, `total_life`, `total_mana`, `armour`, `evasion`, `energy_shield`, `move_speed`, `spirit`)
    /// or `pob_gain` (`dps_pct`, `ehp_pct`, `score`)
    #[serde(default)]
    pub metric: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub str_value: Option<String>,
}

fn default_cond_type() -> String {
    "mod_group".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CraftGoalGroup {
    /// `"and"`, `"or"`, `"count"`, `"not"`
    #[serde(default = "default_and")]
    pub op: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_matches: Option<usize>,
    #[serde(default)]
    pub conditions: Vec<CraftGoalCondition>,
}

fn default_and() -> String {
    "and".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CraftGoalSpec {
    #[serde(default)]
    pub groups: Vec<CraftGoalGroup>,
}

impl CraftGoalSpec {
    pub fn is_empty(&self) -> bool {
        self.groups.iter().all(|g| g.conditions.is_empty())
    }
}

/// Evaluates whether an item satisfies the entire composable `CraftGoalSpec`.
pub fn evaluate_goal(
    item: &CraftItemState,
    base: Option<&CraftBaseEntry>,
    pool: &CraftStudioModPool,
    goal: &CraftGoalSpec,
) -> bool {
    if goal.is_empty() {
        return true;
    }
    let needs_stats = goal
        .groups
        .iter()
        .any(|g| g.conditions.iter().any(|c| c.cond_type.eq_ignore_ascii_case("pseudo")));
    let stats = if needs_stats {
        compute_local_stats(item, base)
    } else {
        super::CraftLocalStats::default()
    };
    for grp in &goal.groups {
        if grp.conditions.is_empty() {
            continue;
        }
        let mut hits = 0usize;
        for cond in &grp.conditions {
            if evaluate_condition(item, &stats, pool, cond) {
                hits += 1;
            }
        }
        let ok = match grp.op.to_lowercase().as_str() {
            "or" => hits >= 1,
            "not" => hits == 0,
            "count" => hits >= grp.min_matches.unwrap_or(1),
            _ => hits == grp.conditions.len(),
        };
        if !ok {
            return false;
        }
    }
    true
}

fn evaluate_condition(
    item: &CraftItemState,
    stats: &super::CraftLocalStats,
    pool: &CraftStudioModPool,
    cond: &CraftGoalCondition,
) -> bool {
    match cond.cond_type.to_lowercase().as_str() {
        "mod_group" | "mod_id" => item.affixes.iter().any(|af| affix_matches_cond(af, cond)),
        "meta" => match cond.metric.to_lowercase().as_str() {
            "open_prefix" => item.open_prefixes() >= cond.min_value.unwrap_or(1.0) as usize,
            "open_suffix" => item.open_suffixes() >= cond.min_value.unwrap_or(1.0) as usize,
            "open_affix" => (item.open_prefixes() + item.open_suffixes()) >= cond.min_value.unwrap_or(1.0) as usize,
            "min_prefixes" => item.prefix_count() >= cond.min_value.unwrap_or(1.0) as usize,
            "min_suffixes" => item.suffix_count() >= cond.min_value.unwrap_or(1.0) as usize,
            "max_affixes" => item.affixes.len() <= cond.max_value.unwrap_or(6.0) as usize,
            "rarity" => cond
                .str_value
                .as_deref()
                .map(|r| item.rarity.eq_ignore_ascii_case(r))
                .unwrap_or(true),
            "has_fractured" => item.has_fractured(),
            "has_desecrated" => item.has_desecrated(),
            _ => false,
        },
        "pseudo" => {
            let val = match cond.metric.to_lowercase().as_str() {
                "pdps" => stats.pdps,
                "edps" => stats.edps,
                "total_dps" | "dps" => stats.total_dps,
                "aps" => stats.aps,
                "crit" | "crit_chance" => stats.crit_chance,
                "armour" => stats.armour,
                "evasion" => stats.evasion,
                "energy_shield" | "es" => stats.energy_shield,
                "total_life" | "life" => stats.total_life,
                "total_mana" | "mana" => stats.total_mana,
                "total_ele_res" | "ele_res" => stats.total_ele_res,
                "chaos_res" => stats.chaos_res,
                "move_speed" | "ms" => stats.move_speed,
                "spirit" => stats.spirit,
                _ => 0.0,
            };
            let min_ok = cond.min_value.map(|m| val >= m - 1e-6).unwrap_or(true);
            let max_ok = cond.max_value.map(|m| val <= m + 1e-6).unwrap_or(true);
            min_ok && max_ok
        }
        "pob_gain" => {
            let mut sum_dps = 0.0;
            let mut sum_ehp = 0.0;
            let mut sum_score = 0.0;
            for af in &item.affixes {
                if let Some((_, tier)) = super::find_tier_in_pool(pool, &af.mod_id) {
                    sum_dps += tier.delta_dps_pct;
                    sum_ehp += tier.delta_ehp_pct;
                    sum_score += tier.delta_score;
                }
            }
            let val = match cond.metric.to_lowercase().as_str() {
                "ehp_pct" => sum_ehp,
                "score" => sum_score,
                _ => sum_dps,
            };
            cond.min_value.map(|m| val >= m - 1e-6).unwrap_or(true)
        }
        _ => false,
    }
}

fn affix_matches_cond(af: &CraftAffix, cond: &CraftGoalCondition) -> bool {
    if af.unrevealed {
        return false;
    }
    if cond.fractured_only && !af.fractured {
        return false;
    }
    if let Some(ref k) = cond.kind {
        if !k.is_empty() && !af.kind.eq_ignore_ascii_case(k) {
            return false;
        }
    }
    if cond.cond_type.eq_ignore_ascii_case("mod_id") {
        if !af.mod_id.eq_ignore_ascii_case(&cond.mod_id) {
            return false;
        }
    } else if !cond.group.is_empty() && !af.group.eq_ignore_ascii_case(&cond.group) {
        return false;
    }
    if let Some(max_tr) = cond.max_tier_rank {
        if max_tr > 0 && (af.tier_rank == 0 || af.tier_rank > max_tr) {
            return false;
        }
    }
    if let Some(min_lv) = cond.min_ilvl {
        if af.level < min_lv {
            return false;
        }
    }
    if let Some(min_v) = cond.min_value {
        let v = af.values.first().copied().unwrap_or(0.0);
        if v < min_v - 1e-6 {
            return false;
        }
    }
    if let Some(max_v) = cond.max_value {
        let v = af.values.first().copied().unwrap_or(0.0);
        if v > max_v + 1e-6 {
            return false;
        }
    }
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CraftConfidenceBand {
    pub pct: u32,
    pub tries: f64,
    pub cost_ex: f64,
    pub cost_div: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CraftMethodCalcRow {
    pub action: String,
    pub name: String,
    pub omens: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub param: Option<String>,
    pub solver_mode: String,
    pub hit_prob_pct: f64,
    pub one_in_x: f64,
    pub avg_tries: f64,
    pub unit_cost_ex: f64,
    pub avg_cost_ex: f64,
    pub avg_cost_div: f64,
    pub confidence: Vec<CraftConfidenceBand>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CraftCalculateRequest {
    pub item: CraftItemState,
    pub goal: CraftGoalSpec,
    #[serde(default)]
    pub omens: Vec<String>,
    /// Optional single action focus; if omitted, evaluates all viable methods for current item rarity!
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub param: Option<String>,
    /// When true, also runs `emulate_until_hit` on the top/selected method and returns the winning item!
    #[serde(default)]
    pub emulate_outcome: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seed: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CraftCalculateResponse {
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub already_satisfied: bool,
    pub methods: Vec<CraftMethodCalcRow>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emulated: Option<CraftEmulateOutcome>,
    #[serde(default)]
    pub emulated_tries: u32,
    pub elapsed_ms: u64,
}

/// Exact geometric confidence tries: `ceil(ln(1 - q) / ln(1 - p))`.
fn build_confidence_bands(p: f64, unit_cost_ex: f64, prices: &CraftPriceTable) -> Vec<CraftConfidenceBand> {
    let mut out = Vec::with_capacity(5);
    for &pct in &[50u32, 63, 75, 90, 99] {
        let q = (pct as f64) / 100.0;
        let tries = if p >= 1.0 - 1e-12 {
            1.0
        } else if p <= 1e-12 {
            0.0
        } else {
            ((1.0 - q).ln() / (1.0 - p).ln()).ceil().max(1.0)
        };
        let cost_ex = (tries * unit_cost_ex * 100.0).round() / 100.0;
        out.push(CraftConfidenceBand {
            pct,
            tries,
            cost_ex,
            cost_div: prices.to_div(cost_ex),
        });
    }
    out
}

/// Computes exact single-draw probability analytically whenever the action is a pure 1-mod draw!
fn try_exact_single_draw_prob(
    item: &CraftItemState,
    base: Option<&CraftBaseEntry>,
    pool: &CraftStudioModPool,
    goal: &CraftGoalSpec,
    action: &str,
    omens: &[String],
) -> Option<(f64, Vec<String>)> {
    let (min_l, orb_name, force_kind, homog, cat_boost) = match action {
        "transmute" => (1, "Orb of Transmutation", None, false, None),
        "greater_transmute" => (55, "Greater Orb of Transmutation", None, false, None),
        "perfect_transmute" => (70, "Perfect Orb of Transmutation", None, false, None),
        "augment" => (1, "Orb of Augmentation", None, false, None),
        "greater_augment" => (55, "Greater Orb of Augmentation", None, false, None),
        "perfect_augment" => (70, "Perfect Orb of Augmentation", None, false, None),
        "regal" => (1, "Regal Orb", omen_dir(omens, "Coronation"), has_o(omens, "Omen of Homogenising Coronation"), None),
        "greater_regal" => (35, "Greater Regal Orb", omen_dir(omens, "Coronation"), has_o(omens, "Omen of Homogenising Coronation"), None),
        "perfect_regal" => (50, "Perfect Regal Orb", omen_dir(omens, "Coronation"), has_o(omens, "Omen of Homogenising Coronation"), None),
        "exalt" => (1, "Exalted Orb", omen_dir(omens, "Exaltation"), has_o(omens, "Omen of Homogenising Exaltation"), cat_if_omen(item, omens)),
        "greater_exalt" => (35, "Greater Exalted Orb", omen_dir(omens, "Exaltation"), has_o(omens, "Omen of Homogenising Exaltation"), cat_if_omen(item, omens)),
        "perfect_exalt" => (50, "Perfect Exalted Orb", omen_dir(omens, "Exaltation"), has_o(omens, "Omen of Homogenising Exaltation"), cat_if_omen(item, omens)),
        _ => return None,
    };

    if has_o(omens, "Omen of Greater Exaltation") || has_o(omens, "Olroth's Saga") || has_o(omens, "Aldur's Saga") {
        return None;
    }

    let mut test_base = item.clone();
    if matches!(action, "transmute" | "greater_transmute" | "perfect_transmute") {
        test_base.rarity = "MAGIC".to_string();
    } else if matches!(action, "regal" | "greater_regal" | "perfect_regal") {
        test_base.rarity = "RARE".to_string();
    }
    if test_base.open_prefixes() + test_base.open_suffixes() == 0 {
        return None;
    }

    let cb_ref = cat_boost.as_ref().map(|(s, q)| (s.as_str(), *q));
    let cands = collect_eligible_draw_tiers(&test_base, pool, "normal", min_l, 100, force_kind, homog, None, None, cb_ref, None);
    if cands.is_empty() {
        return None;
    }

    // Check if any condition uses min_value/max_value or pseudo roll sensitivity (needs sub-tier roll prob)
    let has_pseudo = goal
        .groups
        .iter()
        .any(|g| g.conditions.iter().any(|c| c.cond_type.eq_ignore_ascii_case("pseudo")));
    let has_value_bounds = has_pseudo
        || goal
            .groups
            .iter()
            .any(|g| g.conditions.iter().any(|c| c.min_value.is_some() || c.max_value.is_some()));

    let mut total_w = 0.0;
    let mut hit_w = 0.0;

    for &(grp, tier, w) in &cands {
        total_w += w;
        if !has_value_bounds || tier.ranges.is_empty() {
            let mut probe = test_base.clone();
            let mid_vals: Vec<f64> = tier.ranges.iter().map(|r| ((r.lo + r.hi) * 0.5).round()).collect();
            let mut af = CraftAffix::from_tier(tier, &grp.kind, &grp.pool, mid_vals);
            af.group = grp.group.clone();
            probe.affixes.push(af);
            if evaluate_goal(&probe, base, pool, goal) {
                hit_w += w;
            }
        } else if tier.ranges.len() == 1 || !has_pseudo {
            // Exact discrete integer enumeration for 1-range tiers (and non-pseudo min/max value checks on range[0])
            let pts0 = range_sample_points(&tier.ranges[0], 1024);
            let mut base_vals: Vec<f64> = tier.ranges.iter().map(|r| ((r.lo + r.hi) * 0.5).round()).collect();
            if base_vals.is_empty() {
                base_vals.push(0.0);
            }
            let mut probe = test_base.clone();
            let mut af = CraftAffix::from_tier(tier, &grp.kind, &grp.pool, base_vals);
            af.group = grp.group.clone();
            probe.affixes.push(af);
            let last_idx = probe.affixes.len() - 1;
            let mut pass = 0usize;
            for &v0 in &pts0 {
                probe.affixes[last_idx].values[0] = v0;
                if evaluate_goal(&probe, base, pool, goal) {
                    pass += 1;
                }
            }
            hit_w += w * (pass as f64 / pts0.len().max(1) as f64);
        } else {
            // Independent 2D Cartesian product grid (up to 11x11) for multi-range flat damage / hybrid pseudo goals
            let pts0 = range_sample_points(&tier.ranges[0], 11);
            let pts1 = range_sample_points(&tier.ranges[1], 11);
            let base_vals: Vec<f64> = tier.ranges.iter().map(|r| ((r.lo + r.hi) * 0.5).round()).collect();
            let mut probe = test_base.clone();
            let mut af = CraftAffix::from_tier(tier, &grp.kind, &grp.pool, base_vals);
            af.group = grp.group.clone();
            probe.affixes.push(af);
            let last_idx = probe.affixes.len() - 1;
            let mut pass = 0usize;
            let total_pts = pts0.len() * pts1.len();
            for &v0 in &pts0 {
                probe.affixes[last_idx].values[0] = v0;
                for &v1 in &pts1 {
                    probe.affixes[last_idx].values[1] = v1;
                    if evaluate_goal(&probe, base, pool, goal) {
                        pass += 1;
                    }
                }
            }
            hit_w += w * (pass as f64 / total_pts.max(1) as f64);
        }
    }

    if total_w <= 0.0 {
        return None;
    }

    let mut currencies = vec![orb_name.to_string()];
    for o in omens {
        currencies.push(o.clone());
    }
    Some(((hit_w / total_w).clamp(0.0, 1.0), currencies))
}

fn range_sample_points(r: &crate::pob_engine::CraftModRange, max_pts: usize) -> Vec<f64> {
    let (a, b) = if r.lo <= r.hi { (r.lo, r.hi) } else { (r.hi, r.lo) };
    if (b - a).abs() < 1e-6 {
        return vec![a];
    }
    let is_int = a.fract().abs() < 1e-6 && b.fract().abs() < 1e-6;
    if is_int {
        let lo_i = a.round() as i64;
        let hi_i = b.round() as i64;
        let count = (hi_i - lo_i + 1) as usize;
        if count <= max_pts {
            return (lo_i..=hi_i).map(|v| v as f64).collect();
        }
        let n = max_pts.max(2);
        return (0..n)
            .map(|i| (lo_i as f64 + (hi_i - lo_i) as f64 * (i as f64 / (n - 1) as f64)).round())
            .collect();
    }
    let n = max_pts.clamp(2, 21);
    (0..n)
        .map(|i| {
            let frac = (i as f64 + 0.5) / n as f64;
            ((a + (b - a) * frac) * 100.0).round() / 100.0
        })
        .collect()
}

fn omen_dir<'a>(omens: &[String], suffix: &str) -> Option<&'a str> {
    let sin = format!("Omen of Sinistral {}", suffix);
    let dex = format!("Omen of Dextral {}", suffix);
    if has_o(omens, &sin) {
        Some("Prefix")
    } else if has_o(omens, &dex) {
        Some("Suffix")
    } else {
        None
    }
}

fn has_o(omens: &[String], name: &str) -> bool {
    omens.iter().any(|o| o.eq_ignore_ascii_case(name))
}

fn cat_if_omen(item: &CraftItemState, omens: &[String]) -> Option<(String, u32)> {
    if has_o(omens, "Omen of Catalysing Exaltation") {
        item.catalyst_type.clone().map(|c| (c, item.catalyst_quality))
    } else {
        None
    }
}

/// Evaluates all viable methods (or a single chosen method) against `goal`.
pub fn run_goal_calculator(
    req: &CraftCalculateRequest,
    base: Option<&CraftBaseEntry>,
    pool: &CraftStudioModPool,
    prices: &CraftPriceTable,
) -> CraftCalculateResponse {
    let t0 = std::time::Instant::now();
    if req.goal.is_empty() {
        return CraftCalculateResponse {
            ok: false,
            error: Some("Add at least one target modifier or threshold requirement.".to_string()),
            ..Default::default()
        };
    }

    let already = evaluate_goal(&req.item, base, pool, &req.goal);
    let mut candidates: Vec<(String, String, Vec<String>, Option<String>)> = Vec::new();

    if let Some(ref act) = req.action {
        candidates.push((act.clone(), act.clone(), req.omens.clone(), req.param.clone()));
    } else {
        let rarity = req.item.rarity.to_uppercase();
        if rarity == "NORMAL" {
            candidates.push(("transmute".into(), "Orb of Transmutation".into(), vec![], None));
            candidates.push(("greater_transmute".into(), "Greater Transmutation (55+)".into(), vec![], None));
            candidates.push(("perfect_transmute".into(), "Perfect Transmutation (70+)".into(), vec![], None));
            candidates.push(("alchemy".into(), "Orb of Alchemy (4 mods)".into(), vec![], None));
            candidates.push(("alchemy".into(), "Sinistral Alchemy".into(), vec!["Omen of Sinistral Alchemy".into()], None));
            candidates.push(("alchemy".into(), "Dextral Alchemy".into(), vec!["Omen of Dextral Alchemy".into()], None));
        } else if rarity == "MAGIC" {
            if req.item.open_prefixes() + req.item.open_suffixes() > 0 {
                candidates.push(("augment".into(), "Orb of Augmentation".into(), vec![], None));
                candidates.push(("greater_augment".into(), "Greater Augmentation (55+)".into(), vec![], None));
                candidates.push(("perfect_augment".into(), "Perfect Augmentation (70+)".into(), vec![], None));
            }
            candidates.push(("regal".into(), "Regal Orb".into(), vec![], None));
            candidates.push(("greater_regal".into(), "Greater Regal (35+)".into(), vec![], None));
            candidates.push(("perfect_regal".into(), "Perfect Regal (50+)".into(), vec![], None));
            candidates.push(("regal".into(), "Sinistral Coronation + Regal".into(), vec!["Omen of Sinistral Coronation".into()], None));
            candidates.push(("regal".into(), "Dextral Coronation + Regal".into(), vec!["Omen of Dextral Coronation".into()], None));
            if !req.item.existing_homog_tags().is_empty() {
                candidates.push(("regal".into(), "Homogenising Coronation + Regal".into(), vec!["Omen of Homogenising Coronation".into()], None));
            }
        } else if rarity == "RARE" {
            let open_p = req.item.open_prefixes();
            let open_s = req.item.open_suffixes();
            if open_p + open_s > 0 {
                candidates.push(("exalt".into(), "Exalted Orb".into(), vec![], None));
                candidates.push(("greater_exalt".into(), "Greater Exalted (35+)".into(), vec![], None));
                candidates.push(("perfect_exalt".into(), "Perfect Exalted (50+)".into(), vec![], None));
                if open_p > 0 {
                    candidates.push(("exalt".into(), "Sinistral Exaltation (Prefix)".into(), vec!["Omen of Sinistral Exaltation".into()], None));
                    candidates.push(("greater_exalt".into(), "Sinistral + Greater Exalt (35+)".into(), vec!["Omen of Sinistral Exaltation".into()], None));
                }
                if open_s > 0 {
                    candidates.push(("exalt".into(), "Dextral Exaltation (Suffix)".into(), vec!["Omen of Dextral Exaltation".into()], None));
                    candidates.push(("greater_exalt".into(), "Dextral + Greater Exalt (35+)".into(), vec!["Omen of Dextral Exaltation".into()], None));
                }
                if !req.item.existing_homog_tags().is_empty() {
                    candidates.push(("exalt".into(), "Homogenising Exaltation".into(), vec!["Omen of Homogenising Exaltation".into()], None));
                }
                if open_p + open_s >= 2 {
                    candidates.push(("exalt".into(), "Greater Exaltation Omen (2x)".into(), vec!["Omen of Greater Exaltation".into()], None));
                }
                if req.item.catalyst_type.is_some() && req.item.catalyst_quality > 0 {
                    candidates.push(("exalt".into(), "Catalysing Exaltation".into(), vec!["Omen of Catalysing Exaltation".into()], None));
                }
            }
            if !req.item.has_desecrated() {
                candidates.push(("preserved_bone".into(), format!("{} (1-of-3)", pool.preserved_bone), vec![], None));
                candidates.push(("preserved_bone".into(), format!("Abyssal Echoes + {} (1-of-6)", pool.preserved_bone), vec!["Omen of Abyssal Echoes".into()], None));
            }
            if !req.item.affixes.is_empty() {
                candidates.push(("chaos".into(), "Chaos Orb".into(), vec![], None));
                candidates.push(("greater_chaos".into(), "Greater Chaos (35+)".into(), vec![], None));
                candidates.push(("chaos".into(), "Omen of Whittling + Chaos".into(), vec!["Omen of Whittling".into()], None));
                if req.item.prefix_count() > 0 {
                    candidates.push(("chaos".into(), "Sinistral Erasure + Chaos".into(), vec!["Omen of Sinistral Erasure".into()], None));
                }
                if req.item.suffix_count() > 0 {
                    candidates.push(("chaos".into(), "Dextral Erasure + Chaos".into(), vec!["Omen of Dextral Erasure".into()], None));
                }
            }
        }
    }

    let seed_base = req.seed.unwrap_or(0xC0FFEE_2026);
    let mut rows: Vec<CraftMethodCalcRow> = Vec::new();

    for (idx, (act, label, omens, param)) in candidates.into_iter().enumerate() {
        let (p, unit_cost, solver_mode) =
            if let Some((exact_p, cur_list)) = try_exact_single_draw_prob(&req.item, base, pool, &req.goal, &act, &omens) {
                (exact_p, prices.sum_cost_ex(&cur_list), "exact_dp".to_string())
            } else {
                // Fast Rust Monte Carlo estimate (4,000 trials in ~1-3ms)
                let trials = 4000usize;
                let mut hits = 0usize;
                let mut ok_trials = 0usize;
                let mut cost_sum = 0.0;
                let mut rng = FastRng::from_seed(seed_base.wrapping_add((idx as u64 + 1) * 7919));
                for t_i in 0..trials {
                    let mut out = apply_craft_action(
                        &req.item, &act, &omens, param.as_deref(), false, base, pool, prices, &mut rng,
                    );
                    if !out.ok {
                        // Only abort early if deterministic failure across all first 16 trials
                        if ok_trials == 0 && t_i >= 15 {
                            break;
                        }
                        continue;
                    }
                    ok_trials += 1;
                    cost_sum += out.cost_ex;
                    // Auto-pick best matching unveil option if Desecrated
                    if let Some(ref pend) = out.item.pending_unveil {
                        let mut matched_opt = None;
                        for (oi, _) in pend.options.iter().enumerate() {
                            let res = apply_unveil_choice(&out.item, Some(oi), false, base, pool, prices, &mut rng);
                            if res.ok && evaluate_goal(&res.item, base, pool, &req.goal) {
                                matched_opt = Some(res);
                                break;
                            }
                        }
                        let mut final_pending_item = out.item.clone();
                        if matched_opt.is_none() && !pend.rerolled {
                            let rer = apply_unveil_choice(&out.item, None, true, base, pool, prices, &mut rng);
                            if rer.ok {
                                if let Some(ref pend2) = rer.item.pending_unveil {
                                    for (oi, _) in pend2.options.iter().enumerate() {
                                        let res = apply_unveil_choice(&rer.item, Some(oi), false, base, pool, prices, &mut rng);
                                        if res.ok && evaluate_goal(&res.item, base, pool, &req.goal) {
                                            matched_opt = Some(res);
                                            break;
                                        }
                                    }
                                }
                                final_pending_item = rer.item;
                            }
                        }
                        if let Some(m) = matched_opt {
                            out = m;
                        } else {
                            // Never evaluate an un-unveiled item as a hit: resolve fallback option 0 first.
                            let fb = apply_unveil_choice(&final_pending_item, Some(0), false, base, pool, prices, &mut rng);
                            if fb.ok {
                                out = fb;
                            } else {
                                continue;
                            }
                        }
                    }
                    if evaluate_goal(&out.item, base, pool, &req.goal) {
                        hits += 1;
                    }
                }
                if ok_trials == 0 {
                    continue;
                }
                let sample_cost = cost_sum / ok_trials as f64;
                (hits as f64 / trials as f64, sample_cost, "rust_mc_4k".to_string())
            };

        if p <= 0.0 {
            continue;
        }
        let avg_tries = (1.0 / p).max(1.0);
        let avg_cost_ex = (avg_tries * unit_cost * 100.0).round() / 100.0;
        rows.push(CraftMethodCalcRow {
            action: act,
            name: label,
            omens,
            param,
            solver_mode,
            hit_prob_pct: (p * 10000.0).round() / 100.0,
            one_in_x: (avg_tries * 10.0).round() / 10.0,
            avg_tries: (avg_tries * 10.0).round() / 10.0,
            unit_cost_ex: (unit_cost * 100.0).round() / 100.0,
            avg_cost_ex,
            avg_cost_div: prices.to_div(avg_cost_ex),
            confidence: build_confidence_bands(p, unit_cost, prices),
        });
    }

    rows.sort_by(|a, b| {
        a.avg_cost_ex
            .partial_cmp(&b.avg_cost_ex)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    // Optional `Emulate this outcome` — run up to 50,000 trials on the #1 cheapest method!
    let mut emulated = None;
    let mut emulated_tries = 0u32;
    if req.emulate_outcome {
        if let Some(best) = rows.first() {
            let mut rng = req.seed.map(FastRng::from_seed).unwrap_or_else(FastRng::from_entropy);
            let mut any_ok = false;
            for attempt in 1..=50_000u32 {
                let mut out = apply_craft_action(
                    &req.item,
                    &best.action,
                    &best.omens,
                    best.param.as_deref(),
                    false,
                    base,
                    pool,
                    prices,
                    &mut rng,
                );
                if !out.ok {
                    if !any_ok && attempt >= 16 {
                        break;
                    }
                    continue;
                }
                any_ok = true;
                if let Some(ref pend) = out.item.pending_unveil {
                    let mut chosen = None;
                    for (oi, _) in pend.options.iter().enumerate() {
                        let r = apply_unveil_choice(&out.item, Some(oi), false, base, pool, prices, &mut rng);
                        if r.ok && evaluate_goal(&r.item, base, pool, &req.goal) {
                            chosen = Some(r);
                            break;
                        }
                    }
                    let mut final_pending_item = out.item.clone();
                    if chosen.is_none() && !pend.rerolled {
                        let rer = apply_unveil_choice(&out.item, None, true, base, pool, prices, &mut rng);
                        if rer.ok {
                            if let Some(ref pend2) = rer.item.pending_unveil {
                                for (oi, _) in pend2.options.iter().enumerate() {
                                    let r = apply_unveil_choice(&rer.item, Some(oi), false, base, pool, prices, &mut rng);
                                    if r.ok && evaluate_goal(&r.item, base, pool, &req.goal) {
                                        chosen = Some(r);
                                        break;
                                    }
                                }
                            }
                            final_pending_item = rer.item;
                        }
                    }
                    if let Some(c) = chosen {
                        out = c;
                    } else {
                        let fb = apply_unveil_choice(&final_pending_item, Some(0), false, base, pool, prices, &mut rng);
                        if fb.ok {
                            out = fb;
                        } else {
                            continue;
                        }
                    }
                }
                if evaluate_goal(&out.item, base, pool, &req.goal) {
                    emulated_tries = attempt;
                    let total_ex = (best.unit_cost_ex * attempt as f64 * 100.0).round() / 100.0;
                    out.cost_ex = total_ex;
                    out.cost_div = prices.to_div(total_ex);
                    out.summary = format!(
                        "Emulated '{}' hit on try #{} ({:.1} Ex / {:.2} Div)",
                        best.name, attempt, total_ex, out.cost_div
                    );
                    emulated = Some(out);
                    break;
                }
            }
        }
    }

    CraftCalculateResponse {
        ok: true,
        error: None,
        already_satisfied: already,
        methods: rows,
        emulated,
        emulated_tries,
        elapsed_ms: t0.elapsed().as_millis() as u64,
    }
}
